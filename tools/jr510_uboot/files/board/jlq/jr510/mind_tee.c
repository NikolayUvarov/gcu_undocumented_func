// SPDX-License-Identifier: GPL-2.0
/*
 * MIND Core: the POCO C40's TEE from U-Boot (100005-MOB-0042), the gate of the phone's own Wi-Fi (100005-MOB-0041):
 * the modem starts only through a Trusted Application of Microtrust's TEE (iSEE 3.5, "Soter", in tos_a).
 * The calls and their order follow the stock kernel's isee driver (Xiaomi's frost-r-oss, drivers/teei/300, GPL-2.0;
 * IDs, layouts and order only, no code), the stock bl31's teeid dispatcher and the stock teei_daemon's VFS library,
 * both read from their disassembly:
 *  - fast calls 0xB40000nn: 0x02 the notify queues, 0x07 boot stage 1, 0x09 why the TEE returned, 0x0A its state,
 *    0x0C "a queue entry waits"; standard calls 0x350000nn: 0x00 resume, 0x02 serve the queue, 0x07 an image loaded;
 *  - a call returns 0x54 when an interrupt cut it short (resume); otherwise 0x09 names why it returned: 284 resume,
 *    283 boot step done, 282 entries in the TEE-to-REE queue, 281 load an image (a VFS request), 276 an error;
 *  - three 4 KiB queues (to the TEE, from the TEE, backward answers), 64-byte entries after a 64-byte head;
 *  - backward services the TEE calls: the REE's time (7) and its files (8, a VFS buffer of 512 KiB);
 *  - client API requests: OP-TEE messages in the TEE's shared pool at 0x94E00000 (4 MiB, inside jtee's range).
 * `mind_tee probe` only reads. `mind_tee boot` makes boot stage 1; `mind_tee init` the queues, the services, the pool
 * and the TEE's own TA load; `mind_tee ta NAME ADDR SIZE` lends a file the TEE asks for by name (a TA, staged over
 * fastboot); `mind_tee load UUID` opens a session to a TA (the image loader's driver TA, c0177b3e…, which the
 * verifier needs, stays loaded); `mind_tee open` opens a session to the verifier TA; `mind_tee reg SSID OFFSET` reads one register of a
 * subsystem through it (TZCMD_OP_REG, read). Its buffers are in a 2 MiB region of its own, reserved no-map in the OS's
 * tree (`mind-tee`). Files the TEE asks for other than the lent one are answered "no such file"; nothing is written.
 */

#include <command.h>
#include <display_options.h>
#include <efi_loader.h>
#include <lmb.h>
#include <time.h>
#include <asm/cache.h>
#include <asm/io.h>
#include <linux/arm-smccc.h>
#include <linux/delay.h>
#include <linux/sizes.h>
#include <linux/string.h>
#include <linux/types.h>

#define N_INIT_FC_BUF		0xB4000002
#define N_BOOT_STAGE1		0xB4000007
#define N_GET_NON_IRQ_NUM	0xB4000009
#define N_GET_SE_OS_STATE	0xB400000A
#define N_ADD_TRIGGER		0xB400000C
#define NT_SCHED_T		0x35000000
#define N_INVOKE_T_NQ		0x35000002
#define N_ACK_T_LOAD_IMG	0x35000007
#define SMC_INTERRUPTED		0x54
#define IRQ_ERROR		276
#define IRQ_LOAD_IMG		281
#define IRQ_SWITCH		282
#define IRQ_BOOT		283
#define IRQ_SCHED		284

#define CREAT_FDRV		0x40
#define CREAT_BDRV		0x41
#define LOAD_TEE		0x42
#define CAPI_CALL		0x43
#define BDRV_CALL		0x44
#define SYS_REETIME		7
#define SYS_VFS			8
#define CAPI_CLIENT		0
#define CAPI_REGISTER_POOL	2

#define TEE_REGION		SZ_2M
#define TEE_VFS			0x000000	/* boot stage 1's buffer, 512 KiB, also for image loads */
#define TEE_LOG			0x080000	/* the TEE's log ring, 256 KiB */
#define TEE_LOG_SIZE		0x40000
#define TEE_NQ			0x0C0000	/* three 4 KiB queues */
#define TEE_TIME		0x0C3000	/* the time service's buffer, 4 KiB */
#define TEE_BVFS		0x100000	/* the file service's buffer, 512 KiB */
#define NQ_SIZE			0x1000
#define NQ_ENTRY		64
#define NQ_MAX			(NQ_SIZE / NQ_ENTRY - 1)
#define POOL_BASE		0x94E00000UL	/* the TEE's shared pool (JLQ_SHARE_MEM_ADD) */
#define POOL_SIZE		0x400000
#define POOL_MSG		(POOL_BASE)		/* the message, first page */
#define POOL_BUF		(POOL_BASE + 0x1000)	/* a command's memory reference */
#define ROUNDS			200000
#define WAIT_MS			20000

#define VFS_OPEN		0x11
#define VFS_READ		0x12
#define VFS_CLOSE		0x15
#define VFS_LSEEK		0x18
#define VFS_DATA		0x1000
#define TA_FD			77

#define MSG_OPEN_SESSION	0
#define MSG_INVOKE		1
#define ATTR_VALUE_INPUT	0x1
#define ATTR_TMEM_INOUT		0xb
#define ATTR_META		BIT(8)
#define TZCMD_OP_REG		2

/* The verifier TA (drivers/teei/300/tz_verifier), its UUID as octets and as the file's name. */
static const u8 verifier_uuid[16] = { 0x4c, 0x4a, 0x23, 0xf2, 0x33, 0x00, 0x11, 0xec,
				      0x8a, 0x5a, 0x17, 0x34, 0x8e, 0x13, 0x7f, 0xdd };

struct nq_head { u64 type, max, put, reserved[5]; };
struct nq_entry { u64 cmd, sub, block, param[5]; };
struct msg_param { u64 attr, a, b, c; };
struct msg_arg { u32 cmd, func, session, cancel_id, pad, ret, ret_origin, num_params; struct msg_param p[6]; };

static phys_addr_t tee_base;
static int nq_ready, tee_inited;
static u64 t_nt_get;
/* The files lent to the TEE (TAs, by their UUID's name): `mind_tee ta NAME ADDR SIZE`. */
#define FILES			6
static struct { char name[33]; ulong addr, size, pos; int open; } files[FILES];
static int nfiles;
static u32 session_id;
static int vfs_shown;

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

static void tflush(ulong a, ulong n) { flush_dcache_range(ALIGN_DOWN(a, 64), ALIGN(a + n, 64)); }
static void tinval(ulong a, ulong n) { invalidate_dcache_range(ALIGN_DOWN(a, 64), ALIGN(a + n, 64)); }

static void show(const char *what, ulong fn)
{
	struct arm_smccc_res r = smc(fn, 0, 0, 0);

	printf("TEE: %-20s %08lx: %08lx %08lx\n", what, fn, r.a0, r.a1);
}

static void probe(void)
{
	show("SMCCC version", 0x80000000);
	show("PSCI version", 0x84000000);
	show("secure OS state", N_GET_SE_OS_STATE);
	show("last return reason", N_GET_NON_IRQ_NUM);
}

static void tee_log(ulong tail)
{
	ulong log = tee_base + TEE_LOG, put, sz, from, i;
	char line[160];
	int n = 0;

	tinval(log, TEE_LOG_SIZE);
	put = readl(log + 12);
	sz = readl(log + 16);
	printf("TEE: log ring put %lu, size %lu\n", put, sz);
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
	tflush(tee_base, TEE_REGION);
	printf("TEE: region %09llx +%x (no-map in the OS's tree as mind-tee)\n", (u64)tee_base, TEE_REGION);
	return 0;
}

/* One VFS request in `buf` (teei_daemon's layout: func, size, args at +8; a path or data at +0x1000; the answer's
 * value at +0), answered from the lent TA only. */
static void vfs(ulong buf)
{
	int func, fd, val = -38;
	const char *path = (const char *)(buf + VFS_DATA);

	tinval(buf, VFS_DATA + 256);
	func = readl(buf);
	fd = readl(buf + 8);
	switch (func) {
	case VFS_OPEN: {
		int i;

		val = -2;
		for (i = 0; i < nfiles; i++)
			if (strstr(path, files[i].name)) {
				files[i].open = 1;
				files[i].pos = 0;
				val = TA_FD + i;
				break;
			}
		if (vfs_shown++ < 40)
			printf("TEE: vfs open \"%.100s\" flags %x: %d\n", path, readl(buf + 8), val);
		break;
	}
	case VFS_READ: {
		ulong count = readl(buf + 12), n = 0;

		if (fd >= TA_FD && fd < TA_FD + nfiles && files[fd - TA_FD].open) {
			typeof(files[0]) *f = &files[fd - TA_FD];

			n = min(count, f->size - f->pos);
			n = min(n, (ulong)(0x80000 - VFS_DATA));
			memcpy((void *)(buf + VFS_DATA), (void *)(f->addr + f->pos), n);
			tflush(buf + VFS_DATA, n);
			f->pos += n;
			val = n;
		} else {
			val = -9;
		}
		if (vfs_shown++ < 40)
			printf("TEE: vfs read fd %d count %lu: %d\n", fd, count, val);
		break;
	}
	case VFS_LSEEK: {
		long off = (int)readl(buf + 12), origin = readl(buf + 16), pos;

		if (fd >= TA_FD && fd < TA_FD + nfiles && files[fd - TA_FD].open) {
			typeof(files[0]) *f = &files[fd - TA_FD];

			pos = origin == 0 ? off : origin == 1 ? (long)f->pos + off : (long)f->size + off;
			if (pos < 0 || pos > (long)f->size)
				val = -22;
			else
				val = f->pos = pos;
		} else {
			val = -9;
		}
		if (vfs_shown++ < 40)
			printf("TEE: vfs lseek fd %d %ld/%ld: %d\n", fd, off, origin, val);
		break;
	}
	case VFS_CLOSE:
		if (fd >= TA_FD && fd < TA_FD + nfiles)
			files[fd - TA_FD].open = 0;
		val = 0;
		if (vfs_shown++ < 40)
			printf("TEE: vfs close fd %d\n", fd);
		break;
	default:
		if (vfs_shown++ < 40)
			printf("TEE: vfs func %#x (args %08x %08x %08x): not served\n", func, readl(buf + 8),
			       readl(buf + 12), readl(buf + 16));
		break;
	}
	writel(val, buf);
	writel(0, buf + 4);
	tflush(buf, 8);
}

/* An entry in a queue the REE writes (0: to the TEE, 2: backward answers), then the "an entry waits" call. */
static void nq_put(int queue, u64 cmd, u64 sub, u64 block, u64 p0, u64 p1, u64 p2)
{
	ulong q = tee_base + TEE_NQ + queue * NQ_SIZE;
	struct nq_head *h = (void *)q;
	struct nq_entry *e;

	tinval(q, NQ_SIZE);
	e = (void *)(q + NQ_ENTRY + h->put * NQ_ENTRY);
	e->cmd = cmd;
	e->sub = sub;
	e->block = block;
	e->param[0] = p0;
	e->param[1] = p1;
	e->param[2] = p2;
	e->param[3] = block;
	e->param[4] = 0;
	tflush((ulong)e, NQ_ENTRY);
	h->put = (h->put + 1) % h->max;
	tflush(q, NQ_ENTRY);
	smc(N_ADD_TRIGGER, 0, 0, 0);
}

/* Answers the TEE's entries in its queue to the REE; returns 1 when an entry with `want` came, 2 when an answer
 * was queued for the TEE, 0 otherwise. */
static int nq_drain(u64 want)
{
	ulong q = tee_base + TEE_NQ + NQ_SIZE;
	struct nq_head *h = (void *)q;
	int got = 0;

	tinval(q, NQ_SIZE);
	while (t_nt_get != h->put && h->max) {
		struct nq_entry *e = (void *)(q + NQ_ENTRY + t_nt_get * NQ_ENTRY);

		t_nt_get = (t_nt_get + 1) % h->max;
		if (e->cmd == BDRV_CALL && e->sub == SYS_REETIME) {
			u64 us = timer_get_us();

			nq_put(2, BDRV_CALL, SYS_REETIME, e->block, e->param[0], us / 1000000, us % 1000000);
			got |= 2;
		} else if (e->cmd == BDRV_CALL && e->sub == SYS_VFS) {
			vfs(tee_base + TEE_BVFS);
			nq_put(2, BDRV_CALL, SYS_VFS, e->block, 0, 0, 0);
			got |= 2;
		} else if (e->cmd == want) {
			got |= 1;
		} else {
			printf("TEE: queue entry %llx/%llx block %llx not expected\n", e->cmd, e->sub, e->block);
		}
	}
	return got & 1 ? 1 : got;
}

/* Makes call `fn` and answers the TEE until the step ends: boot (283) for a raw call, or an entry `want`. */
static int tee_run(ulong fn, ulong a1, ulong a2, u64 want, const char *what)
{
	ulong ret = smc(fn, a1, a2, 0).a0, why = 0;
	int round, loads = 0;
	ulong start = get_timer(0);

	for (round = 0; round < ROUNDS; round++) {
		int got;

		if (ret == SMC_INTERRUPTED) {
			ret = smc(NT_SCHED_T, 0, 0, 0).a0;
			continue;
		}
		why = smc(N_GET_NON_IRQ_NUM, 0, 0, 0).a0;
		if (why == IRQ_SCHED) {
			ret = smc(NT_SCHED_T, 0, 0, 0).a0;
			continue;
		}
		if (why == IRQ_LOAD_IMG) {
			loads++;
			vfs(tee_base + TEE_VFS);
			ret = smc(N_ACK_T_LOAD_IMG, 0, 0, 0).a0;
			continue;
		}
		if (why == IRQ_BOOT && !want)
			break;
		if (why == IRQ_ERROR) {
			printf("TEE: %s: the secure OS reported an error, state %08lx\n", what,
			       smc(N_GET_SE_OS_STATE, 0, 0, 0).a0);
			return -1;
		}
		if (why == IRQ_SWITCH || (why == IRQ_BOOT && want)) {
			got = nq_ready ? nq_drain(want) : 0;
			if (got == 1)
				break;
			if (got == 2) {
				ret = smc(N_INVOKE_T_NQ, 0, 0, 0).a0;
				continue;
			}
			/* Nothing to answer yet: the TEE runs on its own interrupts; look again. */
			if (get_timer(start) > WAIT_MS) {
				printf("TEE: %s: no answer within %d ms (reason %lu)\n", what, WAIT_MS, why);
				return -1;
			}
			mdelay(1);
			ret = 0x45;
			continue;
		}
		printf("TEE: %s: stopped on reason %lu, return %08lx\n", what, why, ret);
		return -1;
	}
	printf("TEE: %s: done after %d rounds, %d image loads, %lu ms (reason %lu)\n", what, round, loads,
	       get_timer(start), why);
	return round < ROUNDS ? 0 : -1;
}

static int boot(void)
{
	int ret;

	if (take_region())
		return -1;
	probe();
	ret = tee_run(N_BOOT_STAGE1, tee_base + TEE_VFS, tee_base + TEE_LOG, 0, "boot stage 1");
	printf("TEE: secure OS state %08lx\n", smc(N_GET_SE_OS_STATE, 0, 0, 0).a0);
	return ret;
}

/* A queue entry for the TEE and its answer: N_INVOKE_T_NQ, then the TEE's entry `cmd` back. */
static int nq_call(u64 cmd, u64 sub, u64 p0, u64 p1, const char *what)
{
	nq_put(0, cmd, sub, 0x1000 + cmd, p0, p1, 0);
	return tee_run(N_INVOKE_T_NQ, 0, 0, cmd, what);
}

static int init(void)
{
	ulong nq = tee_base + TEE_NQ;
	int i;

	if (!tee_base && boot())
		return -1;
	if (tee_inited)
		return 0;
	if (tee_run(N_INIT_FC_BUF, nq, 3 * NQ_SIZE, 0, "notify queues"))
		return -1;
	tinval(nq, 3 * NQ_SIZE);
	if (readl(nq) > 0 && readl(nq) < 100)
		printf("TEE: version \"%.*s\"\n", readl(nq), (char *)(nq + 4));
	memset((void *)nq, 0, 3 * NQ_SIZE);
	for (i = 0; i < 3; i++) {
		struct nq_head *h = (void *)(nq + i * NQ_SIZE);

		h->type = i == 2 ? 3 : i;
		h->max = NQ_MAX;
	}
	tflush(nq, 3 * NQ_SIZE);
	nq_ready = 1;
	t_nt_get = 0;
	if (nq_call(CREAT_BDRV, SYS_REETIME, tee_base + TEE_TIME, 0x1000, "time service") ||
	    nq_call(CREAT_BDRV, SYS_VFS, tee_base + TEE_BVFS, 0x80000, "file service"))
		return -1;
	memset((void *)POOL_BASE, 0, 0x2000);
	tflush(POOL_BASE, 0x2000);
	if (nq_call(CAPI_CALL, CAPI_REGISTER_POOL, POOL_BASE, POOL_SIZE, "shared pool"))
		return -1;
	if (nq_call(LOAD_TEE, 0, 0, 0, "the TEE's own loads"))
		return -1;
	tee_inited = 1;
	return 0;
}

static int capi(struct msg_arg *m, const char *what)
{
	memcpy((void *)POOL_MSG, m, sizeof(*m));
	tflush(POOL_MSG, sizeof(*m));
	if (nq_call(CAPI_CALL, CAPI_CLIENT, POOL_MSG, 32, what))
		return -1;
	tinval(POOL_MSG, sizeof(*m));
	memcpy(m, (void *)POOL_MSG, sizeof(*m));
	printf("TEE: %s: ret %08x origin %u session %u\n", what, m->ret, m->ret_origin, m->session);
	return m->ret ? -1 : 0;
}

/* A session to the TA `uuid` (16 octets); its number in *session. The TEE asks for the TA's file through the VFS. */
static int open_session(const u8 *uuid, u32 *session, const char *what)
{
	struct msg_arg m = { 0 };

	if (init())
		return -1;
	m.cmd = MSG_OPEN_SESSION;
	m.num_params = 6;
	m.p[0].attr = ATTR_VALUE_INPUT | ATTR_META;
	memcpy(&m.p[0].a, uuid, 16);
	m.p[1].attr = ATTR_VALUE_INPUT | ATTR_META;
	memcpy(&m.p[1].a, uuid, 16);
	m.p[1].c = 0;	/* TEEC_LOGIN_PUBLIC */
	if (capi(&m, what))
		return -1;
	*session = m.session;
	return 0;
}

static int open_verifier(void)
{
	return open_session(verifier_uuid, &session_id, "open the verifier TA");
}

/* 32 hex digits to 16 octets. */
static int parse_uuid(const char *hex, u8 *out)
{
	int i;

	if (strlen(hex) != 32)
		return -1;
	for (i = 0; i < 16; i++) {
		char two[3] = { hex[2 * i], hex[2 * i + 1], 0 };

		out[i] = hextoul(two, NULL);
	}
	return 0;
}

/* TZCMD_OP_REG read: { ssid, op 0, offset, value } in a memory reference; the TA fills the value. */
static int reg_read(u32 ssid, u32 offset)
{
	struct msg_arg m = { 0 };
	u32 *op = (u32 *)POOL_BUF;

	if (!session_id && open_verifier())
		return -1;
	op[0] = ssid;
	op[1] = 0;
	op[2] = offset;
	op[3] = 0xdeadbeef;
	tflush(POOL_BUF, 16);
	m.cmd = MSG_INVOKE;
	m.func = TZCMD_OP_REG;
	m.session = session_id;
	m.num_params = 4;
	m.p[0].attr = ATTR_TMEM_INOUT;
	m.p[0].a = POOL_BUF;
	m.p[0].b = 16;
	m.p[0].c = 1;
	if (capi(&m, "TZCMD_OP_REG read"))
		return -1;
	tinval(POOL_BUF, 16);
	printf("TEE: subsystem %u register +%#x reads %08x\n", ssid, offset, op[3]);
	return 0;
}

static int do_mind_tee(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	int ret = 0;

	if (argc < 2 || !strcmp(argv[1], "probe")) {
		probe();
		return CMD_RET_SUCCESS;
	}
	if (!strcmp(argv[1], "boot")) {
		ret = boot();
	} else if (!strcmp(argv[1], "init")) {
		ret = init();
	} else if (!strcmp(argv[1], "ta") && argc == 5 && nfiles < FILES && strlen(argv[2]) == 32) {
		typeof(files[0]) *f = &files[nfiles++];

		strlcpy(f->name, argv[2], sizeof(f->name));
		f->addr = hextoul(argv[3], NULL);
		f->size = hextoul(argv[4], NULL);
		printf("TEE: lent %s: %lx +%lx, starts %02x %02x %02x %02x\n", f->name, f->addr, f->size,
		       readb(f->addr), readb(f->addr + 1), readb(f->addr + 2), readb(f->addr + 3));
	} else if (!strcmp(argv[1], "load") && argc == 3) {
		u8 uuid[16];
		u32 s;

		if (parse_uuid(argv[2], uuid))
			return CMD_RET_USAGE;
		ret = open_session(uuid, &s, "load a TA");
	} else if (!strcmp(argv[1], "open")) {
		ret = open_verifier();
	} else if (!strcmp(argv[1], "reg") && argc == 4) {
		ret = reg_read(hextoul(argv[2], NULL), hextoul(argv[3], NULL));
	} else if (!strcmp(argv[1], "log")) {
		if (!tee_base)
			return CMD_RET_FAILURE;
		tee_log(argc > 2 ? hextoul(argv[2], NULL) : 0x1000);
		return CMD_RET_SUCCESS;
	} else {
		return CMD_RET_USAGE;
	}
	return ret ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
}

U_BOOT_CMD(mind_tee, 5, 0, do_mind_tee, "the phone's TEE (Microtrust iSEE): probe, boot, init, TA, session, register",
	   "probe | boot | init | ta NAME ADDR SIZE | load UUID | open | reg SSID OFFSET | log [BYTES]  (numbers in hex)");
