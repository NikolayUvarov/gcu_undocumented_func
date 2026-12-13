// SPDX-License-Identifier: GPL-2.0
/*
 * MIND Core: the POCO C40's TEE from U-Boot (100005-MOB-0042), the gate of the phone's own Wi-Fi (100005-MOB-0041):
 * the modem starts only through a Trusted Application of Microtrust's TEE (iSEE 3.5, "Soter", in tos_a).
 * The calls and their order follow the stock kernel's isee driver (Xiaomi's frost-r-oss, drivers/teei/300, GPL-2.0;
 * function IDs and order only, no code) and the stock bl31's teeid dispatcher, read from its disassembly:
 *  - fast calls 0xB40000nn (N_*): 0x07 boot stage 1 (x1 a 512 KiB buffer, x2 the TEE's 256 KiB log ring), 0x09 the
 *    reason of the last return, 0x0A the secure OS's state; standard call 0x35000000 (NT_SCHED_T) resumes it;
 *  - a call returns 0x54 when an interrupt cut it short (resume with NT_SCHED_T); otherwise 0x09 names why it
 *    returned: 284 schedule (resume), 283 boot done, 282 a notify-queue entry, 281 load an image, 276 an error.
 * `mind_tee probe` makes only calls that read: SMCCC and PSCI versions, the trusted OS's UID, the secure OS's state
 * and the last reason. `mind_tee boot` makes boot stage 1 in a 2 MiB region of its own, which the OS's tree then
 * reserves no-map (`mind-tee`), so MIND never takes memory the TEE writes. Nothing is written outside that region.
 */

#include <command.h>
#include <display_options.h>
#include <efi_loader.h>
#include <lmb.h>
#include <asm/cache.h>
#include <asm/io.h>
#include <linux/arm-smccc.h>
#include <linux/sizes.h>
#include <linux/string.h>
#include <linux/types.h>

#define N_BOOT_STAGE1		0xB4000007
#define N_GET_NON_IRQ_NUM	0xB4000009
#define N_GET_SE_OS_STATE	0xB400000A
#define NT_SCHED_T		0x35000000
#define SMC_INTERRUPTED		0x54
#define IRQ_ERROR		276
#define IRQ_LOAD_IMG		281
#define IRQ_SWITCH		282
#define IRQ_BOOT		283
#define IRQ_SCHED		284

#define TEE_REGION		SZ_2M
#define TEE_VFS			0		/* boot stage 1's buffer, 512 KiB (VFS_SIZE) */
#define TEE_VFS_SIZE		0x80000
#define TEE_LOG			0x80000		/* the TEE's log ring, 256 KiB (TZ_LOG_SIZE) */
#define TEE_LOG_SIZE		0x40000
#define BOOT_ROUNDS		20000

static phys_addr_t tee_base;

/* The region `mind_tee boot` took, for the OS's tree (jr510.c's ft_board_setup); false before. */
bool mind_tee_region(u64 *base, u64 *size)
{
	if (!tee_base)
		return false;
	*base = tee_base;
	*size = TEE_REGION;
	return true;
}

static struct arm_smccc_res smc(ulong fn, ulong a1, ulong a2, ulong a3)
{
	struct arm_smccc_res r;

	arm_smccc_smc(fn, a1, a2, a3, 0, 0, 0, 0, &r);
	return r;
}

static void show(const char *what, ulong fn, ulong a1)
{
	struct arm_smccc_res r = smc(fn, a1, 0, 0);

	printf("TEE: %-22s %08lx: %08lx %08lx %08lx %08lx\n", what, fn, r.a0, r.a1, r.a2, r.a3);
}

static void probe(void)
{
	show("SMCCC version", 0x80000000, 0);
	show("PSCI version", 0x84000000, 0);
	show("trusted OS UID", 0xBF00FF01, 0);
	show("trusted OS revision", 0xBF00FF03, 0);
	show("secure OS state", N_GET_SE_OS_STATE, 0);
	show("last return reason", N_GET_NON_IRQ_NUM, 0);
}

/* The TEE's log ring (magic, magic, alloc, put, size, then the text): its last `tail` bytes, line by line. */
static void tee_log(ulong tail)
{
	ulong log = tee_base + TEE_LOG, put, sz, from, i;
	char line[160];
	int n = 0;

	invalidate_dcache_range(log, log + TEE_LOG_SIZE);
	put = readl(log + 12);
	sz = readl(log + 16);
	printf("TEE: log ring magic %08x %08x, alloc %u, put %lu, size %lu\n", readl(log), readl(log + 4),
	       readl(log + 8), put, sz);
	if (!sz || (sz & (sz - 1)) || sz > TEE_LOG_SIZE - 20 || !put)
		return;
	from = put > tail ? put - tail : 0;
	if (put - from > sz)
		from = put - sz;
	for (i = from; i < put; i++) {
		char c = readb(log + 20 + (i & (sz - 1)));

		if (c == '\n' || n == sizeof(line) - 1) {
			line[n] = 0;
			printf("TEE| %s\n", line);
			n = 0;
		} else if (c >= 32 && c < 127) {
			line[n++] = c;
		}
	}
	if (n) {
		line[n] = 0;
		printf("TEE| %s\n", line);
	}
}

static int take_region(void)
{
	phys_addr_t addr = 0xFFFFFFFFUL;

	if (tee_base)
		return 0;
	if (lmb_alloc_mem(LMB_MEM_ALLOC_MAX, SZ_2M, &addr, TEE_REGION, LMB_NOMAP)) {
		printf("TEE: no 2 MiB below 4 GiB for the TEE's buffers\n");
		return -1;
	}
	if (IS_ENABLED(CONFIG_EFI_LOADER))
		efi_add_memory_map(addr, TEE_REGION, EFI_RESERVED_MEMORY_TYPE);
	tee_base = addr;
	memset((void *)tee_base, 0, TEE_REGION);
	flush_dcache_range(tee_base, tee_base + TEE_REGION);
	printf("TEE: region %09llx +%x (no-map in the OS's tree as mind-tee)\n", (u64)tee_base, TEE_REGION);
	return 0;
}

/* Boot stage 1, then resume until the secure OS says the boot is done, asks for something, or fails. */
static int boot(void)
{
	struct arm_smccc_res r;
	ulong ret, why = 0, last = ~0UL;
	int round, interrupted = 0, sched = 0;

	if (take_region())
		return CMD_RET_FAILURE;
	probe();
	printf("TEE: boot stage 1: buffer %09llx, log %09llx\n", (u64)tee_base + TEE_VFS, (u64)tee_base + TEE_LOG);
	r = smc(N_BOOT_STAGE1, tee_base + TEE_VFS, tee_base + TEE_LOG, 0);
	ret = r.a0;
	for (round = 0; round < BOOT_ROUNDS; round++) {
		if (ret == SMC_INTERRUPTED) {
			interrupted++;
			ret = smc(NT_SCHED_T, 0, 0, 0).a0;
			continue;
		}
		why = smc(N_GET_NON_IRQ_NUM, 0, 0, 0).a0;
		if (why != last || ret != 0x45)
			printf("TEE: round %d: returned %08lx, reason %lu\n", round, ret, why);
		last = why;
		if (why == IRQ_SCHED) {
			sched++;
			ret = smc(NT_SCHED_T, 0, 0, 0).a0;
			continue;
		}
		break;
	}
	printf("TEE: %d rounds, %d interrupted, %d scheduled; secure OS state %08lx\n", round, interrupted, sched,
	       smc(N_GET_SE_OS_STATE, 0, 0, 0).a0);
	switch (why) {
	case IRQ_BOOT:
		printf("TEE: boot stage 1 done\n");
		break;
	case IRQ_LOAD_IMG:
		invalidate_dcache_range(tee_base, tee_base + 256);
		printf("TEE: the TEE asks to load an image; the buffer starts:\n");
		print_buffer(tee_base, (void *)tee_base, 4, 32, 8);
		break;
	case IRQ_ERROR:
		printf("TEE: the secure OS reported an error\n");
		break;
	default:
		printf("TEE: stopped on reason %lu after %d rounds (not answered)\n", why, round);
		break;
	}
	tee_log(4096);
	return why == IRQ_BOOT ? CMD_RET_SUCCESS : CMD_RET_FAILURE;
}

static int do_mind_tee(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	if (argc < 2 || !strcmp(argv[1], "probe")) {
		probe();
		return CMD_RET_SUCCESS;
	}
	if (!strcmp(argv[1], "boot"))
		return boot();
	if (!strcmp(argv[1], "log")) {
		if (!tee_base) {
			printf("TEE: not booted from U-Boot\n");
			return CMD_RET_FAILURE;
		}
		tee_log(argc > 2 ? simple_strtoul(argv[2], NULL, 0) : 4096);
		return CMD_RET_SUCCESS;
	}
	return CMD_RET_USAGE;
}

U_BOOT_CMD(mind_tee, 3, 0, do_mind_tee, "the phone's TEE (Microtrust iSEE): probe, boot stage 1, its log",
	   "probe\n  calls that only read: versions, UID, the secure OS's state\n"
	   "mind_tee boot\n  boot stage 1 in a 2 MiB region the OS's tree reserves\n"
	   "mind_tee log [bytes]\n  the TEE's log ring");
