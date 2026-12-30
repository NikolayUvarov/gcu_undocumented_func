// SPDX-License-Identifier: GPL-2.0
/*
 * MIND Core: U-Boot on the POCO C40 (Xiaomi frost, JLQ JR510), the kernel of boot_a (100005-MOB-0027).
 * The stock bootloader (JLQ's EDK2 UEFI) starts U-Boot at EL2 with its device tree in x0; DRAM,
 * clocks, the PMIC and the display stay as it left them. Its tree gives the memory and the reserved
 * ranges: no-map ranges are left out of the MMU map, and every range is kept out of U-Boot's
 * allocator, out of the EFI memory map (as reserved) and is passed on in the OS's tree.
 * Coloured marks in the bottom row of the screen tell how far U-Boot got before its screen console:
 * 0 first instruction (white), 1 C code (orange), 2 the bootloader's tree read (yellow), 3 memory
 * set (lime), 4 relocated, driver model up (green), 5 reserved ranges kept (cyan), 6 MMC layer up
 * (blue). A red bar above them means U-Boot stopped on an error. The console then clears the screen.
 */

#include <button.h>
#include <command.h>
#include <console.h>
#include <cpu_func.h>
#include <dm.h>
#include <dm/device-internal.h>
#include <efi_loader.h>
#include <env.h>
#include <event.h>
#include <fastboot.h>
#include <linux/arm-smccc.h>
#include "live_seed.h"
#include <fdt_support.h>
#include <fdtdec.h>
#include <init.h>
#include <lmb.h>
#include <sysreset.h>
#include <time.h>
#include <membuf.h>
#include <version_string.h>
#include <u-boot/sha256.h>
#include <asm/armv8/mmu.h>
#include <asm/global_data.h>
#include <asm/io.h>
#include <asm/system.h>
#include <dm/lists.h>
#include <dm/root.h>
#include <linux/delay.h>
#include <linux/libfdt.h>
#include <linux/sizes.h>
#include <power/pmic.h>

DECLARE_GLOBAL_DATA_PTR;

/* The scanout of Mali-D32 layer 0 as the bootloader leaves it (the probe, 2026-12-12). */
#define FB_BASE			0xA0000000UL
#define FB_W			720
#define FB_H			1650
#define FB_STRIDE		2880
#define D32_LAYER0		0x30600400UL
#define D32_LAYER_CTRL		0xD0
#define D32_LAYER_P0		0x100
/* DRAM when the bootloader's tree is missing: 3 GiB from 0x80000000 (the probe). */
#define DRAM_BASE		0x80000000UL
#define DRAM_SIZE		0xC0000000UL
#define DRAM_END		(DRAM_BASE + DRAM_SIZE)
/* U-Boot stays below 4 GiB. */
#define RAM_TOP_LIMIT		0x100000000ULL
/* The AP watchdog (DesignWare); the bootloader leaves it off. */
#define WDT_BASE		0x30707000UL
/* PM6125 RTC alarm data: the stock kernel writes the reboot reason here (jlq-poweroff.c). */
#define PM_REBOOT_REASON	0x6140
#define REBOOT_BOOTLOADER	3
/* PON registers the stock bootloader prints at boot: the reason and its counter. */
#define PM_PON_REASON1		0x0808
#define PM_PON_84C		0x084C

/* Where the bootloader puts the ramdisk when the tree names none: its window, 0xC0000000 to 0xC6400000. */
#define RAMDISK_WINDOW		0xC0000000UL
#define RAMDISK_WINDOW_END	0xC6400000UL
/* MIND's volume in vendor_boot_a's ramdisk (100005-MOB-0029): a text header, the image's first 512 bytes. */
#define RAMVOL_MAGIC		"MIND-RAMVOL 1\n"
#define RAMVOL_HEADER		512
#define RAMVOL_MAX		(96UL << 20)
/*
 * MIND-LOG 1 (100005-MOB-0031): a text ring that a warm reset keeps, in the tree's ramoops range. MIND's kernel
 * gets its first part as /reserved-memory/mind-log (compatible "mind,log"); U-Boot keeps its own last 256 KiB.
 */
#define MLOG_MAGIC		"MIND-LOG"
#define MLOG_KEY		0x474F4C2D444E494DULL	/* the magic as a little-endian u64 */
#define MLOG_HEADER		64
#define MLOG_CLOSED		1
#define MLOG_UBOOT_SIZE		SZ_256K
#define MLOG_COMPATIBLE		"mind,log"

/* The TEE's shared pool (JLQ_SHARE_MEM_ADD in the stock isee driver), inside jtee's range (100005-MOB-0042). */
#define TEE_POOL_BASE		0x94E00000ULL
#define TEE_POOL_SIZE		0x400000ULL

#define MAX_MEM			4
#define MAX_RSV			40
#define MAX_MAP			(MAX_MEM + MAX_RSV + 2)

struct mind_range {
	u64 base;
	u64 size;
	bool nomap;
	char name[28];
};

#include "wcn_handoff.h"

/* In .data: written before relocation, copied with the image. mind_prev_fdt is set by mind_entry.S. */
ulong mind_prev_fdt __section(".data");
static struct mind_range mem[MAX_MEM] __section(".data");
static int mem_count __section(".data");
static struct mind_range rsv[MAX_RSV] __section(".data");
static int rsv_count __section(".data");
static int from_dtb __section(".data");
/* The ramdisk the bootloader loaded, from /chosen of its tree; 0 when the tree names none. */
static u64 rd_start __section(".data");
static u64 rd_end __section(".data");
static struct mm_region jr510_mem_map[MAX_MAP] __section(".data");
struct mm_region *mem_map = jr510_mem_map;

/* The ranges the stock tree of V13.0.17.0 reserves, used only when the bootloader's tree is not found. */
static const struct mind_range known_rsv[] = {
	{ 0x80000000, 0x8000000, true, "modem" },
	{ 0x88000000, 0x200000, true, "qbl" },
	{ 0x88200000, 0x100000, true, "msadp" },
	{ 0x88300000, 0x200000, true, "smem" },
	{ 0x88700000, 0x200000, true, "wlan_msa" },
	{ 0x90000000, 0x200000, true, "atf" },
	{ 0x90200000, 0x5000000, true, "jtee" },
	{ 0x95400000, 0x2000000, true, "adsp_mem_1" },
	{ 0x97400000, 0x400000, false, "adsp_mem_2" },
	{ 0x97800000, 0x400000, true, "adsp_mem_3" },
	{ 0x98000000, 0x200000, true, "bridge_share_mem" },
	{ 0x98200000, 0x100000, true, "sshub_share_mem" },
	{ 0x98300000, 0x500000, true, "npu_reserved" },
	{ 0xA0000000, 0xC00000, false, "logo_mem_region" },
	{ 0xA0C00000, 0x1A00000, false, "sdi" },
	{ 0xA2600000, 0x80000, false, "cm4_dump_mem" },
	{ 0xE0000000, 0x400000, false, "ramoops" },
};

/* Draws mark n (0..7) in the bottom row: 72x64 at x = 16 + 88n, y = 1550. */
void mind_mark(int n, u32 colour)
{
	ulong x0 = 16 + n * 88, y0 = FB_H - 100, x, y;

	for (y = y0; y < y0 + 64; y++)
		for (x = x0; x < x0 + 72; x++)
			writel(colour, FB_BASE + y * FB_STRIDE + x * 4);
	flush_dcache_range(FB_BASE + y0 * FB_STRIDE, FB_BASE + (y0 + 64) * FB_STRIDE);
}

/* bootstage_error (a hang, a panic) paints a red bar above the marks. */
void show_boot_progress(int val)
{
	ulong x, y;

	if (val >= 0)
		return;
	for (y = FB_H - 160; y < FB_H - 120; y++)
		for (x = 0; x < FB_W; x++)
			writel(0xFFE00000, FB_BASE + y * FB_STRIDE + x * 4);
	flush_dcache_range(FB_BASE + (FB_H - 160) * FB_STRIDE, FB_BASE + (FB_H - 120) * FB_STRIDE);
}

/* The bootloader's tree, if x0 pointed at one in DRAM. */
static const void *prev_fdt(void)
{
	const void *fdt = (const void *)mind_prev_fdt;

	/* From 1 GiB: QEMU's virt machine, which the host test uses, puts its tree there. */
	if (mind_prev_fdt < SZ_1G || mind_prev_fdt >= DRAM_END || (mind_prev_fdt & 7) || fdt_check_header(fdt))
		return NULL;
	return fdt;
}

static u64 read_cells(const fdt32_t *p, int cells)
{
	u64 v = 0;

	while (cells--)
		v = (v << 32) | fdt32_to_cpu(*p++);
	return v;
}

static void add_rsv(u64 base, u64 size, bool nomap, const char *name)
{
	if (!size || rsv_count >= MAX_RSV)
		return;
	rsv[rsv_count].base = base;
	rsv[rsv_count].size = size;
	rsv[rsv_count].nomap = nomap;
	strlcpy(rsv[rsv_count].name, name, sizeof(rsv[rsv_count].name));
	rsv_count++;
}

/* Reads /memory, /reserved-memory (static ranges) and /memreserve/ from the bootloader's tree. */
static void read_prev_fdt(void)
{
	const void *fdt = prev_fdt();
	int node, len, ac, sc, rac, rsc, i;
	const fdt32_t *reg;

	if (from_dtb || mem_count)
		return;
	if (fdt) {
		ac = fdt_address_cells(fdt, 0);
		sc = fdt_size_cells(fdt, 0);
		fdt_for_each_subnode(node, fdt, 0) {
			const char *type = fdt_getprop(fdt, node, "device_type", NULL);

			if (!type || strcmp(type, "memory"))
				continue;
			reg = fdt_getprop(fdt, node, "reg", &len);
			for (i = 0; reg && (i + ac + sc) * 4 <= len && mem_count < MAX_MEM; i += ac + sc) {
				u64 base = read_cells(reg + i, ac), size = read_cells(reg + i + ac, sc);

				if (!size)
					continue;
				mem[mem_count].base = base;
				mem[mem_count].size = size;
				strlcpy(mem[mem_count].name, "memory", sizeof(mem[0].name));
				mem_count++;
			}
		}
		node = fdt_path_offset(fdt, "/reserved-memory");
		if (node >= 0) {
			int sub;

			rac = fdt_address_cells(fdt, node);
			rsc = fdt_size_cells(fdt, node);
			fdt_for_each_subnode(sub, fdt, node) {
				reg = fdt_getprop(fdt, sub, "reg", &len);
				for (i = 0; reg && (i + rac + rsc) * 4 <= len; i += rac + rsc)
					add_rsv(read_cells(reg + i, rac), read_cells(reg + i + rac, rsc),
						fdt_getprop(fdt, sub, "no-map", NULL) != NULL,
						fdt_get_name(fdt, sub, NULL));
			}
		}
		node = fdt_path_offset(fdt, "/chosen");
		if (node >= 0) {
			int la = 0, lb = 0;
			const fdt32_t *a = fdt_getprop(fdt, node, "linux,initrd-start", &la);
			const fdt32_t *b = fdt_getprop(fdt, node, "linux,initrd-end", &lb);

			if (a && b && (la == 4 || la == 8) && (lb == 4 || lb == 8)) {
				rd_start = read_cells(a, la / 4);
				rd_end = read_cells(b, lb / 4);
			}
		}
		for (i = 0; i < fdt_num_mem_rsv(fdt); i++) {
			u64 base, size;

			if (!fdt_get_mem_rsv(fdt, i, &base, &size))
				add_rsv(base, size, true, "memreserve");
		}
		from_dtb = 1;
	}
	if (!mem_count) {
		mem[0].base = DRAM_BASE;
		mem[0].size = DRAM_SIZE;
		strlcpy(mem[0].name, "memory (default)", sizeof(mem[0].name));
		mem_count = 1;
	}
	if (!fdt)
		for (i = 0; i < ARRAY_SIZE(known_rsv); i++)
			add_rsv(known_rsv[i].base, known_rsv[i].size, known_rsv[i].nomap, known_rsv[i].name);
}

/* The MMU map: devices below DRAM, then DRAM without the no-map ranges, so nothing speculates into them. */
static void build_mem_map(void)
{
	struct mind_range cut[MAX_RSV];
	int n = 0, m = 0, i, j;

	for (i = 0; i < rsv_count; i++)
		if (rsv[i].nomap)
			cut[n++] = rsv[i];
	for (i = 1; i < n; i++)
		for (j = i; j > 0 && cut[j].base < cut[j - 1].base; j--) {
			struct mind_range t = cut[j];

			cut[j] = cut[j - 1];
			cut[j - 1] = t;
		}

	jr510_mem_map[m].virt = jr510_mem_map[m].phys = 0;
	jr510_mem_map[m].size = DRAM_BASE;
	jr510_mem_map[m].attrs = PTE_BLOCK_MEMTYPE(MT_DEVICE_NGNRNE) | PTE_BLOCK_NON_SHARE |
				 PTE_BLOCK_PXN | PTE_BLOCK_UXN;
	m++;
	for (i = 0; i < mem_count; i++) {
		u64 start = ALIGN(mem[i].base, SZ_4K), end = ALIGN_DOWN(mem[i].base + mem[i].size, SZ_4K);

		for (j = 0; j <= n && m < MAX_MAP - 1; j++) {
			u64 hole = j < n ? ALIGN_DOWN(cut[j].base, SZ_4K) : end;
			u64 next = j < n ? ALIGN(cut[j].base + cut[j].size, SZ_4K) : end;

			if (hole > end)
				hole = end;
			if (hole > start) {
				jr510_mem_map[m].virt = jr510_mem_map[m].phys = start;
				jr510_mem_map[m].size = hole - start;
				jr510_mem_map[m].attrs = PTE_BLOCK_MEMTYPE(MT_NORMAL) | PTE_BLOCK_INNER_SHARE;
				m++;
			}
			if (next > start)
				start = next;
			if (start >= end)
				break;
		}
	}
	/* SMEM, no-map, as device memory for `mind_wcn`'s reads (100005-MOB-0041). */
	for (i = 0; i < n && m < MAX_MAP - 1; i++)
		if (!strncmp(cut[i].name, "smem", 4) && !(cut[i].base & (SZ_4K - 1)) && !(cut[i].size & (SZ_4K - 1))) {
			jr510_mem_map[m].virt = jr510_mem_map[m].phys = cut[i].base;
			jr510_mem_map[m].size = cut[i].size;
			jr510_mem_map[m].attrs = PTE_BLOCK_MEMTYPE(MT_DEVICE_NGNRNE) | PTE_BLOCK_NON_SHARE |
						 PTE_BLOCK_PXN | PTE_BLOCK_UXN;
			m++;
		}
	/* The modem's regions, no-map, as device memory for `mind_tee pil`'s copies: nothing speculates into them. */
	for (i = 0; i < n && m < MAX_MAP - 1; i++)
		if ((!strncmp(cut[i].name, "modem", 5) || !strncmp(cut[i].name, "qbl", 3)) &&
		    !(cut[i].base & (SZ_4K - 1)) && !(cut[i].size & (SZ_4K - 1))) {
			jr510_mem_map[m].virt = jr510_mem_map[m].phys = cut[i].base;
			jr510_mem_map[m].size = cut[i].size;
			jr510_mem_map[m].attrs = PTE_BLOCK_MEMTYPE(MT_DEVICE_NGNRNE) | PTE_BLOCK_NON_SHARE |
						 PTE_BLOCK_PXN | PTE_BLOCK_UXN;
			m++;
		}
	/* The TEE's shared pool inside jtee's no-map range, cacheable as its kernel driver maps it (100005-MOB-0042). */
	for (i = 0; i < n && m < MAX_MAP - 1; i++)
		if (cut[i].base <= TEE_POOL_BASE && cut[i].base + cut[i].size >= TEE_POOL_BASE + TEE_POOL_SIZE) {
			jr510_mem_map[m].virt = jr510_mem_map[m].phys = TEE_POOL_BASE;
			jr510_mem_map[m].size = TEE_POOL_SIZE;
			jr510_mem_map[m].attrs = PTE_BLOCK_MEMTYPE(MT_NORMAL) | PTE_BLOCK_INNER_SHARE;
			m++;
			break;
		}
	jr510_mem_map[m].virt = jr510_mem_map[m].phys = 0;
	jr510_mem_map[m].size = 0;
	jr510_mem_map[m].attrs = 0;
}

/* The SMEM range `build_mem_map` mapped as device memory: the first no-map range whose name starts with "smem". */
bool mind_smem_range(u64 *base, u64 *size)
{
	int i;

	for (i = 0; i < rsv_count; i++)
		if (rsv[i].nomap && !strncmp(rsv[i].name, "smem", 4) && !(rsv[i].base & (SZ_4K - 1)) &&
		    !(rsv[i].size & (SZ_4K - 1)) && rsv[i].size >= SZ_64K) {
			*base = rsv[i].base;
			*size = rsv[i].size;
			return true;
		}
	return false;
}

/* Many small ranges need more tables than the default estimate. */
u64 get_page_table_size(void)
{
	return SZ_2M;
}

/* The first C code. */
int mach_cpu_init(void)
{
	mind_mark(1, 0xFFFF8000);	/* orange */
	return 0;
}

int board_early_init_f(void)
{
	read_prev_fdt();
	mind_mark(2, 0xFFFFFF00);	/* yellow: the bootloader's tree read */
	return 0;
}

int dram_init(void)
{
	read_prev_fdt();
	build_mem_map();
	gd->ram_base = mem[0].base;
	gd->ram_size = mem[0].size;
	mind_mark(3, 0xFF80FF00);	/* lime: memory set */
	return 0;
}

int dram_init_banksize(void)
{
	int i;

	for (i = 0; i < CONFIG_NR_DRAM_BANKS; i++) {
		gd->dram[i].start = i < mem_count ? mem[i].base : 0;
		gd->dram[i].size = i < mem_count ? mem[i].size : 0;
	}
	return 0;
}

/* Below 4 GiB and below any reserved range in the 256 MiB under the top. */
phys_addr_t board_get_usable_ram_top(phys_size_t total_size)
{
	u64 top = min_t(u64, mem[0].base + mem[0].size, RAM_TOP_LIMIT);
	bool moved = true;
	int i;

	while (moved) {
		moved = false;
		for (i = 0; i < rsv_count; i++) {
			u64 b = rsv[i].base, e = rsv[i].base + rsv[i].size;

			if (b < top && e > top - SZ_256M && b >= mem[0].base + SZ_256M) {
				top = ALIGN_DOWN(b, SZ_2M);
				moved = true;
			}
		}
	}
	return top;
}

int board_init(void)
{
	mind_mark(4, 0xFF00C000);	/* green: relocated, driver model up */
	return 0;
}

static int kept_ok __section(".data");
static int kept_bad __section(".data");

static bool in_dram(u64 base, u64 size)
{
	int i;

	for (i = 0; i < mem_count; i++)
		if (base < mem[i].base + mem[i].size && base + size > mem[i].base)
			return true;
	return false;
}

static void keep_range(const char *name, u64 base, u64 size)
{
	phys_addr_t addr = base;
	efi_status_t eret = EFI_SUCCESS;
	int ret;

	/* A range outside DRAM (adsp_mem_4 is in SRAM) is nobody's to allocate. */
	if (!in_dram(base, size))
		return;
	ret = lmb_alloc_mem(LMB_MEM_ALLOC_ADDR, 0, &addr, size, LMB_NOMAP);

	/* After lmb (which tells EFI "boot services data"), EFI is told "reserved": the OS never takes it. */
	if (IS_ENABLED(CONFIG_EFI_LOADER))
		eret = efi_add_memory_map(base, size, EFI_RESERVED_MEMORY_TYPE);
	if (ret || eret != EFI_SUCCESS) {
		printf("MIND: %s %09llx +%08llx not kept: lmb %d efi %lu\n", name, base, size, ret,
		       (ulong)(eret & ~EFI_ERROR_MASK));
		kept_bad++;
	} else {
		kept_ok++;
	}
}

/* Every reserved range out of lmb and the EFI map; the bootloader's tree kept for reading. */
int board_early_init_r(void)
{
	const void *fdt = prev_fdt();
	int i;

	mind_mark(5, 0xFF00FFFF);	/* cyan: reserved ranges kept */
	for (i = 0; i < rsv_count; i++)
		keep_range(rsv[i].name, rsv[i].base, rsv[i].size);
	if (fdt)
		keep_range("bootloader's tree", ALIGN_DOWN(mind_prev_fdt, SZ_4K),
			   ALIGN(fdt_totalsize(fdt) + (mind_prev_fdt & (SZ_4K - 1)), SZ_4K));
	return 0;
}

static int mind_after_mmc(void)
{
	mind_mark(6, 0xFF4080FF);	/* blue: the MMC layer up, the console next */
	return 0;
}
EVENT_SPY_SIMPLE(EVT_SETTINGS_R, mind_after_mmc);

/* A short name for the screen: the node name up to '@', without "_region" or "_mem". */
static void short_name(char *out, const char *name)
{
	int n = 0;

	while (name[n] && name[n] != '@' && n < 10)
		n++;
	memcpy(out, name, n);
	out[n] = 0;
}

#ifndef CONFIG_MMC_WRITE
void mind_touch_fixup(void *blob);
#endif
bool mind_usb_host_ready(void);
bool mind_tee_region(u64 *base, u64 *size);
bool mind_usb_gadget_ready(void);

/* The trusted bench sends the seed before replacing the fastboot buffer with the ISO. */
static struct live_seed boot_seed __aligned(64);

int mind_modem_start(ulong buf);
bool mind_wcn_unused(void);
static enum wcn_phase modem_phase;

#ifdef CONFIG_MIND_SD_WCN
static const u32 trial_utc;
#else
static int start_live_modem(void *data, u32 size)
{
	static const u8 expected[] = {
		0xf8, 0xc7, 0x93, 0xbd, 0x68, 0x5c, 0x25, 0xb3, 0x18, 0x01, 0x03, 0x65, 0xd7, 0x5e, 0x4c, 0xcf,
		0xb9, 0x98, 0xd2, 0x05, 0xd8, 0xe3, 0x84, 0xdb, 0x7a, 0x27, 0xb4, 0xd9, 0x4a, 0x14, 0xa8, 0xf1,
	};
	u8 sum[SHA256_SUM_LEN];
	bool fresh = modem_phase == WCN_OFF;
	int ret = -1;

	modem_phase = WCN_BLOCKED;
	if ((ulong)data != CONFIG_FASTBOOT_BUF_ADDR || size != 0x2c4a000 || size > CONFIG_FASTBOOT_BUF_SIZE)
		return -1;
	sha256_csum_wd(data, size, sum, SZ_1M);
	if (fresh && !memcmp(sum, expected, sizeof(sum)) && !boot_seed.state &&
	    from_dtb && !kept_bad && wcn_board(gd->fdt_blob) && wcn_reserved(rsv, rsv_count) &&
	    mind_wcn_unused())
		ret = mind_modem_start((ulong)data);
	memset(data, 0, size);
	flush_dcache_range((ulong)data, (ulong)data + size);
	if (!ret)
		modem_phase = WCN_AUTHENTICATED;
	return ret;
}

#ifndef CONFIG_MMC_WRITE
/* Separate, transient USB input for the paired handset. No copy in the ISO or the device tree. */
#define WCN_INPUT 0xb8000000UL
#define WCN_BYTES (10 * SZ_1M)
static bool wcn_input;

static int stage_wcn_input(void *data, u32 size)
{
	phys_addr_t base = WCN_INPUT;
	int ret = -1;

	if ((ulong)data != CONFIG_FASTBOOT_BUF_ADDR || size > CONFIG_FASTBOOT_BUF_SIZE)
		return -1;
	if (modem_phase == WCN_AUTHENTICATED && !wcn_input && !boot_seed.state &&
	    size == WCN_BYTES && !lmb_alloc_mem(LMB_MEM_ALLOC_ADDR, 0, &base, WCN_BYTES, LMB_NOMAP) &&
	    base == WCN_INPUT && efi_add_memory_map(base, WCN_BYTES, EFI_RESERVED_MEMORY_TYPE) == EFI_SUCCESS) {
		memcpy((void *)base, data, WCN_BYTES);
		flush_dcache_range(base, base + WCN_BYTES);
		wcn_input = true;
		ret = 0;
	} else {
		modem_phase = WCN_BLOCKED;
	}
	memset(data, 0, size);
	flush_dcache_range((ulong)data, ALIGN((ulong)data + size, 64));
	return ret;
}

static int publish_wcn_input(void *blob)
{
	struct fdt_memory r = { .start = WCN_INPUT, .end = WCN_INPUT + WCN_BYTES - 1 };
	fdt32_t reg[] = { 0, cpu_to_fdt32(WCN_INPUT), 0, cpu_to_fdt32(WCN_BYTES) };
	int n;

	if (fdtdec_add_reserved_memory(blob, "wcn-private", &r, NULL, 0, NULL, FDTDEC_RESERVED_MEMORY_NO_MAP))
		return -FDT_ERR_BADSTATE;
	n = fdt_add_subnode(blob, 0, "wcn-input@b8000000");
	if (n < 0 || fdt_setprop_string(blob, n, "compatible", "mind,jr510-wcn-input-v1") ||
	    fdt_setprop(blob, n, "reg", reg, sizeof(reg)) || fdt_setprop_string(blob, n, "status", "okay"))
		return -FDT_ERR_BADSTATE;
	return 0;
}
#endif
#ifdef CONFIG_MMC_WRITE
/* A card session is bound to the checked EFI loader and carries fresh time and entropy. */
static u32 trial_utc;

static int trial_packet(void *data, u32 size)
{
	u8 *p = data;
	u32 stamp;
	int ret = -1;

	if ((ulong)data != CONFIG_FASTBOOT_BUF_ADDR || size != 76)
		return -1;
	stamp = (u32)p[72] << 24 | p[73] << 16 | p[74] << 8 | p[75];
	if (!boot_seed.state && !trial_utc && modem_phase == WCN_OFF && from_dtb && !kept_bad &&
		!memcmp(p, "MIND-S01", 8) && stamp >= 1767225600 && stamp < 4102444800U) {
		memcpy(p, "MIND-R01", 8);
		if (!seed_take(&boot_seed, p, 72) && !env_set("mind_sd_trial", "1")) {
			trial_utc = stamp;
			ret = 0;
		}
	}
	seed_wipe(data, 76);
	flush_dcache_range((ulong)data, (ulong)data + 128);
	return ret;
}

static int do_mind_trial(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	u8 digest[SHA256_SUM_LEN];
	ulong len = env_get_hex("filesize", 0);

	if (!trial_utc || boot_seed.state != 1 || !len || len > SZ_1M ||
		env_get_hex("kernel_addr_r", 0) != 0xc8000000 || env_get_yesno("mind_auto") != 1)
		return CMD_RET_FAILURE;
	sha256_csum_wd((const u8 *)0xc8000000, len, digest, SZ_1M);
	if (seed_bind(&boot_seed, digest, 1))
		return CMD_RET_FAILURE;
	return CMD_RET_SUCCESS;
}

U_BOOT_CMD(mind_trial, 1, 0, do_mind_trial, "verify the bench card's root loader before EFI", "");
#endif

#endif

#ifdef CONFIG_MIND_SD_AUTOBOOT
#include <fs.h>
#include <part.h>
#include "sd_tree.h"
#ifdef CONFIG_MIND_SD_WCN_ACCEL
#include "sd_host_tree.h"
#include "gauge_clock.h"
int mind_otg_boot(void);
bool mind_otg_stop(void);
static bool mind_log_range(u64 *base, u64 *size);
static void mind_log_keep(ulong at);
#endif
#ifdef CONFIG_MIND_SD_WCN
#include "sd_radio.h"
#include "sd_radio_tree.h"
#endif
#ifdef CONFIG_MIND_SD_WCN_TOUCH
static int touch_missing(void);
int mind_touch_setup(void);
#endif
#include "sd_autoboot.h"
#if defined(CONFIG_MIND_SD_TOUCH) || defined(CONFIG_MIND_SD_WCN_TOUCH)
#include "sd_touch.h"
#ifdef CONFIG_MIND_SD_RADIO_FILES
#include <asm/unaligned.h>
#include "sd_release.h"
#endif
#endif
#endif

#ifndef CONFIG_MIND_SD_WCN
void fastboot_oem_board(char *cmd_parameter, void *data, u32 size, char *response)
{
#ifdef CONFIG_MIND_SD_RADIO_FILES
	if (cmd_parameter && !strcmp(cmd_parameter, "radio-files") && release_install(data, size))
		fastboot_okay("release files verified", response);
	else
		fastboot_fail("release files refused", response);
	return;
#elif defined(CONFIG_MIND_SD_TOUCH)
	if (cmd_parameter && !strcmp(cmd_parameter, "touch-files") && touch_install(data, size))
		fastboot_okay("Novatek files verified", response);
	else
		fastboot_fail("Novatek files refused", response);
	return;
#endif
	int ret;
	struct arm_smccc_res result;

#ifndef CONFIG_MMC_WRITE
	if (cmd_parameter && !strcmp(cmd_parameter, "wcn-input")) {
		if (stage_wcn_input(data, size))
			fastboot_fail("private input refused", response);
		else
			fastboot_okay(NULL, response);
		return;
	}
#endif
#ifdef CONFIG_MIND_SD_AUTOBOOT
	if (cmd_parameter && !strcmp(cmd_parameter, "sd-enroll")) {
		bool ok = (ulong)data == CONFIG_FASTBOOT_BUF_ADDR && sd_enroll(data, size);

		if ((ulong)data == CONFIG_FASTBOOT_BUF_ADDR) {
			seed_wipe(data, 128);
			flush_dcache_range((ulong)data, (ulong)data + 128);
		}
		if (ok)
			fastboot_okay("enrolled", response);
		else
			fastboot_fail("card enrollment refused", response);
		return;
	}
#endif
#ifdef CONFIG_MMC_WRITE
	if (cmd_parameter && !strcmp(cmd_parameter, "sd-trial")) {
		if (trial_packet(data, size))
			fastboot_fail("bad card session", response);
		else
			fastboot_okay(NULL, response);
		return;
	}
#endif
	if (cmd_parameter && !strcmp(cmd_parameter, "live-modem")) {
		if (start_live_modem(data, size))
			fastboot_fail("modem handoff refused", response);
		else
			fastboot_okay("modem authenticated", response);
		return;
	}
	if (cmd_parameter && !strcmp(cmd_parameter, "trng-version")) {
		arm_smccc_smc(0x84000050, 0, 0, 0, 0, 0, 0, 0, &result);
		printf("MIND: Arm TRNG version status %08x\n", (u32)result.a0);
		fastboot_okay(NULL, response);
		return;
	}
	if (!cmd_parameter || strcmp(cmd_parameter, "live-seed") ||
	    (ulong)data != CONFIG_FASTBOOT_BUF_ADDR) {
		fastboot_fail("expected live-seed", response);
		return;
	}
	ret = seed_take(&boot_seed, data, size);
	seed_wipe(data, 72);
	flush_dcache_range((ulong)data, (ulong)data + 128);
	if (ret)
		fastboot_fail("bad Live seed packet", response);
	else
		fastboot_okay(NULL, response);
}

#endif

static int set_live_seed(void *blob, const void *bytes, int len)
{
	int chosen = fdt_path_offset(blob, "/chosen");

	if (chosen < 0 || fdt_getprop(blob, chosen, "rng-seed", NULL))
		return -1;
	return fdt_setprop(blob, chosen, "rng-seed", bytes, len);
}

/*
 * The OS's tree: every reserved range, as no-map so EFI keeps it reserved; the microSD host and the DWC2 enabled, the
 * DWC2 marked `mind,usb-host` when it is set up for the host role (100005-MOB-0040); ssi1 and the GPIO block for touch.
 */
int ft_board_setup(void *blob, struct bd_info *bd)
{
	int i, ret;
#ifndef CONFIG_MIND_SD_WCN
	int node;
#endif
	u64 tee_b, tee_s;
	bool reservation_error = false;

	char nm[11];

	for (i = 0; i < rsv_count; i++) {
		struct fdt_memory r = { .start = rsv[i].base, .end = rsv[i].base + rsv[i].size - 1 };

		/* The node is named <name>@<address>: the bootloader's names carry an '@' already. */
		short_name(nm, rsv[i].name);
		if (!strcmp(nm, "ramoops") && rsv[i].size > MLOG_UBOOT_SIZE + SZ_64K) {
			/* The ramoops range: MIND's log ring (100005-MOB-0031), then U-Boot's own block. */
			static const char *compat = MLOG_COMPATIBLE;
			struct fdt_memory u = { .start = r.end + 1 - MLOG_UBOOT_SIZE, .end = r.end };

			r.end = u.start - 1;
			ret = fdtdec_add_reserved_memory(blob, "mind-log", &r, &compat, 1, NULL,
							 FDTDEC_RESERVED_MEMORY_NO_MAP) ||
			      fdtdec_add_reserved_memory(blob, "uboot-log", &u, NULL, 0, NULL,
							 FDTDEC_RESERVED_MEMORY_NO_MAP);
		} else {
			ret = fdtdec_add_reserved_memory(blob, nm, &r, NULL, 0, NULL,
							 FDTDEC_RESERVED_MEMORY_NO_MAP);
		}
		if (ret) {
			reservation_error = true;
			printf("MIND: the OS tree lacks reserved %s: %d\n", rsv[i].name, ret);
		}
	}
	/* The TEE's buffers, when `mind_tee boot` started it (100005-MOB-0042): the TEE writes them after U-Boot too. */
	if (!IS_ENABLED(CONFIG_MIND_SD_RADIO_FILES) && mind_tee_region(&tee_b, &tee_s)) {
		struct fdt_memory t = { .start = tee_b, .end = tee_b + tee_s - 1 };

		if (fdtdec_add_reserved_memory(blob, "mind-tee", &t, NULL, 0, NULL, FDTDEC_RESERVED_MEMORY_NO_MAP)) {
			reservation_error = true;
			printf("MIND: the OS tree lacks reserved mind-tee\n");
		}
	}
#ifdef CONFIG_MIND_SD_AUTOBOOT
	if (sd_handoff) {
#ifdef CONFIG_MIND_SD_WCN_ACCEL
		u64 log_base, log_size;
		int role = -1;
		bool ready = false;
#else
		bool ready = env_get_yesno("mind_sd_usb") == 1 && mind_usb_gadget_ready();
#endif

		sd_handoff = false;
#ifdef CONFIG_MIND_SD_WCN
		if (radio_owned) {
			struct fdt_memory r = { .start = RADIO_INPUT, .end = RADIO_INPUT + RADIO_SIZE - 1 };
			bool verified = from_dtb && !kept_bad && !reservation_error && boot_seed.state == 2 &&
					mind_wcn_unused() && mind_tee_region(&tee_b, &tee_s) && wcn_reserved(rsv, rsv_count);

			if (!verified || fdtdec_add_reserved_memory(blob, "wcn-private", &r, NULL, 0, NULL,
								   FDTDEC_RESERVED_MEMORY_NO_MAP) ||
			    radio_tree(blob, &modem_phase, verified))
				reservation_error = true;
		} else if (modem_phase != WCN_OFF) {
			reservation_error = true;
		}
#ifdef CONFIG_MIND_SD_WCN_ACCEL
		if (!reservation_error && boot_seed.state == 2) {
			role = mind_otg_boot();
			ready = role == 0 && mind_usb_gadget_ready();
		}
#endif
		ret = reservation_error || boot_seed.state != 2 ? -1 :
#else
		ret = reservation_error || boot_seed.state != 2 || modem_phase != WCN_OFF ? -1 :
#endif
		      sd_tree(blob, sd_stamp, ready, env_get("serial#"));
#if defined(CONFIG_MIND_SD_TOUCH) || defined(CONFIG_MIND_SD_WCN_TOUCH)
		if (ret >= 0 && mind_touch_fixup(blob))
			ret = -1;
#endif
#ifdef CONFIG_MIND_SD_WCN_ACCEL
		if (ret == 0 && role == 1)
			ret = sd_host_tree(blob) ? -1 : 2;
		if (ret >= 0 && !mind_gauge_fixup(blob))
			printf("MIND SD: I2C6 unavailable, no battery reader\n");
#endif
		if (ret < 0) {
			printf("MIND SD: device tree handoff refused\n");
			seed_wipe(&boot_seed, sizeof(boot_seed));
		} else {
#ifdef CONFIG_MIND_SD_WCN_ACCEL
			printf("MIND SD: USB %s\n", ret == 2 ? "OTG host" : ret ? "PC gadget" : "off, local boot");
#else
			printf("MIND SD: USB gadget %s\n", ret ? "ready" : "unavailable, local boot");
#endif
			ret = seed_publish(&boot_seed, blob, set_live_seed);
		}
#ifdef CONFIG_MIND_SD_WCN_ACCEL
		if (ret && !mind_otg_stop())
			printf("MIND SD: OTG shutdown failed\n");
		/* Capture the USB decision made after the pre-EFI log snapshot. */
		if (from_dtb && !kept_bad && !reservation_error && mind_log_range(&log_base, &log_size))
			mind_log_keep(log_base + log_size - MLOG_UBOOT_SIZE);
#endif
#ifdef CONFIG_MIND_SD_WCN
		if (ret)
			radio_drop();
#endif
		flush_dcache_range((ulong)&boot_seed, (ulong)&boot_seed + 128);
		return ret;
	}
#endif
#ifdef CONFIG_MIND_SD_WCN
	/* Only the verified SD branch above may publish a private input. Never enter the Live fallback. */
	radio_drop();
	seed_wipe(&boot_seed, sizeof(boot_seed));
	flush_dcache_range((ulong)&boot_seed, (ulong)&boot_seed + 128);
	return -1;
#else
	node = fdt_path_offset(blob, "/mmc@34456000");
	if (node >= 0)
		fdt_setprop_string(blob, node, "status", "okay");
	/* The DWC2 too, disabled for U-Boot only because its host and gadget drivers both match it (mind_usb.c). */
	node = fdt_path_offset(blob, "/usb@30740000");
	if (node >= 0) {
		fdt_setprop_string(blob, node, "status", "okay");
		if (mind_usb_host_ready()) {
			fdt_setprop_empty(blob, node, "mind,usb-host");
			printf("MIND: the DWC2 is set up for the host role: marked mind,usb-host for MIND\n");
		} else if (mind_usb_gadget_ready()) {
			/* The device role: the link's line on the PC's cable, with the phone's serial number (100005-DRV-0152). */
			const char *serial = env_get("serial#");

			fdt_setprop_string(blob, node, "mind,usb-gadget", serial ? serial : "");
#ifdef CONFIG_MMC_WRITE
			if (trial_utc && boot_seed.state == 2 &&
				fdt_setprop_u32(blob, node, "mind,bench-utc", trial_utc))
				return -1;
#endif
#ifndef CONFIG_MIND_SD_WCN
			printf("MIND: the DWC2 is set up for the device role: marked mind,usb-gadget (%s) for MIND\n",
			       serial ? serial : "no serial");
#endif
		}
	}
#ifndef CONFIG_MMC_WRITE
	mind_touch_fixup(blob);
#endif
	if (!IS_ENABLED(CONFIG_MIND_SD_RADIO_FILES) && modem_phase != WCN_OFF) {
		bool ready = from_dtb && !kept_bad && !reservation_error && mind_wcn_unused() &&
			     mind_tee_region(&tee_b, &tee_s) && wcn_reserved(rsv, rsv_count) &&
			     boot_seed.state == 2;

		ret = wcn_publish(blob, &modem_phase, ready);
#ifndef CONFIG_MMC_WRITE
		if (!ret && wcn_input)
			ret = publish_wcn_input(blob);
#endif
		if (ret) {
			printf("MIND: modem handoff refused (%d)\n", ret);
			seed_wipe(&boot_seed, sizeof(boot_seed));
			flush_dcache_range((ulong)&boot_seed, (ulong)&boot_seed + 128);
			return ret;
		}
		printf("MIND: modem authenticated, six WCN windows for the staged ISO\n");
	}
	ret = seed_publish(&boot_seed, blob, set_live_seed);
	flush_dcache_range((ulong)&boot_seed, (ulong)&boot_seed + 128);
	return ret;
#endif
}

static const char *el_name(void)
{
	static const char *const names[] = { "EL0", "EL1", "EL2", "EL3" };

	return names[current_el() & 3];
}

static struct udevice *mind_pmic(void)
{
	struct udevice *pmic;

	if (uclass_get_device_by_name(UCLASS_PMIC, "pmic@0", &pmic))
		return NULL;
	return pmic;
}

static int boot_reason __section(".data") = -1;

/* The facts on one screen: entry, tree, memory, map, reserved ranges, display, PMIC. */
static void mind_info(void)
{
	const void *fdt = prev_fdt();
	char nm[11];
	int i;

	printf("MIND Core U-Boot, POCO C40 (JLQ JR510), 100005-MOB-0027: %s, at %08lx\n", el_name(),
	       gd->relocaddr);
	if (fdt) {
		int node = fdt_path_offset(fdt, "/chosen");
		const char *compat = fdt_getprop(fdt, 0, "compatible", NULL);
		const char *args = node >= 0 ? fdt_getprop(fdt, node, "bootargs", NULL) : NULL;

		printf("tree %08lx %s, %u bytes\n", mind_prev_fdt, compat ? compat : "?", fdt_totalsize(fdt));
		if (!IS_ENABLED(CONFIG_MIND_SD_TOUCH) && !IS_ENABLED(CONFIG_MIND_SD_WCN) && args)
			printf("bootargs %.240s\n", args);
	} else {
		printf("tree at %08lx NOT FOUND: defaults\n", mind_prev_fdt);
	}
	for (i = 0; i < mem_count; i++)
		printf("%s %09llx +%09llx; top %09llx\n", mem[i].name, mem[i].base, mem[i].size,
		       (u64)gd->ram_top);
	printf("map:");
	for (i = 0; jr510_mem_map[i].size; i++)
		printf(" %llx+%llx", jr510_mem_map[i].phys, jr510_mem_map[i].size);
	printf("\nreserved %d (* no-map); kept from lmb and EFI %d, failed %d\n", rsv_count, kept_ok,
	       kept_bad);
	for (i = 0; i < rsv_count; i++) {
		short_name(nm, rsv[i].name);
		printf("%-10s%c%08llx+%07llx%s", nm, rsv[i].nomap ? '*' : ' ', rsv[i].base, rsv[i].size,
		       i % 2 ? "\n" : "  ");
	}
	if (rsv_count % 2)
		printf("\n");
	printf("D32 L0 ctrl %08x plane %08x; WDT ctrl %08x; CNTFRQ %lu\n",
	       readl(D32_LAYER0 + D32_LAYER_CTRL), readl(D32_LAYER0 + D32_LAYER_P0), readl(WDT_BASE),
	       (ulong)get_tbclk());
	printf("ramdisk %09llx..%09llx (linux,initrd)\n", rd_start, rd_end);
	printf("PMIC reboot reason at start %d (3 = bootloader); auto fastboot %s\n", boot_reason,
	       env_get("mind_auto") ? env_get("mind_auto") : "?");
}

/*
 * The phone's serial number from the bootloader's bootargs (androidboot.serialno), as serial# for U-Boot's own
 * fastboot: with the stock fastboot's USB IDs, Windows then sees the device it already shares with WSL (100005-MOB-0031).
 */
static void mind_serial(void)
{
	const void *fdt = prev_fdt();
	int node = fdt ? fdt_path_offset(fdt, "/chosen") : -1;
	const char *args = node >= 0 ? fdt_getprop(fdt, node, "bootargs", NULL) : NULL;
	const char *p = args ? strstr(args, "androidboot.serialno=") : NULL;
	char serial[32];
	int n;

	if (!p) {
		printf("MIND: no androidboot.serialno in the bootargs: U-Boot's fastboot has no serial\n");
		return;
	}
	p += strlen("androidboot.serialno=");
	n = strcspn(p, " \t\n");
	if (!n || n >= sizeof(serial))
		return;
	memcpy(serial, p, n);
	serial[n] = 0;
	env_set("serial#", serial);
#if !defined(CONFIG_MIND_SD_WCN) && !defined(CONFIG_MIND_SD_TOUCH)
	printf("MIND: serial %s, from the bootargs\n", serial);
#endif
}

#ifdef CONFIG_MIND_SD_WCN_ACCEL
#include "charge.h"
#include "gauge.h"
#include "meter.h"

static int do_mind_fastboot(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[]);

bool mind_charge_panel(bool lit);

static void charge_display(bool show, bool cable)
{
	if (show)
		meter_paint((unsigned int *)FB_BASE, gauge_percent(), cable);
	else
		memset((void *)FB_BASE, 0, FB_STRIDE * FB_H);
	flush_dcache_range(FB_BASE, FB_BASE + FB_H * FB_STRIDE);
	mind_charge_panel(show);
}

/* Use the Cortex-A55 physical counter event stream while only polling the key and cable. */
static void charge_wait(void)
{
	ulong start = get_timer(0);

	do {
		asm volatile("wfe" ::: "memory");
	} while (get_timer(start) < 50);
}

static void frost_power(struct udevice *pmic)
{
	struct charge_state state = {0};
	struct frost_start s;
	struct arm_smccc_res res;
	u64 old, events;
	int rt;

	if (pmic_reg_read(pmic, 0x804) != 1 || pmic_reg_read(pmic, 0x805) != 4)
		return;
	s.pon = pmic_reg_read(pmic, 0x8c0);
	s.warm = pmic_reg_read(pmic, 0x8c2);
	s.poff = pmic_reg_read(pmic, 0x8c5);
	s.sequence = pmic_reg_read(pmic, 0x8c7);
	printf("MIND: PM6125 PON %d WARM %d POFF %d SEQ %d TRIGGERS %d\n",
	       s.pon, s.warm, s.poff, s.sequence, pmic_reg_read(pmic, 0x880));
	if (!charge_start(s, boot_reason) || current_el() != 2 ||
	    readl(D32_LAYER0 + D32_LAYER_P0) != FB_BASE)
		return;
	rt = pmic_reg_read(pmic, 0x810);
	if (rt < 0 || rt == 255 || (rt & 2))
		return;
	asm volatile("mrs %0, cnthctl_el2" : "=r"(old));
	events = (old & ~0xfcULL) | CNTHCTL_EL2_EVNT_I(15) | CNTHCTL_EL2_EVNT_EN;
	asm volatile("msr cnthctl_el2, %0; isb" :: "r"(events) : "memory");
	charge_display(true, rt & 4);
	state.lit_at = get_timer(0);
	for (;;) {
		charge_wait();
		rt = pmic_reg_read(pmic, 0x810);
		switch (charge_step(&state, get_timer(0), rt)) {
		case STAY:
			continue;
		case SHOW:
			charge_display(true, rt & 4);
			continue;
		case BLANK:
			charge_display(false, false);
			continue;
		case OFF:
			charge_display(false, false);
			if (charge_off(pmic)) {
				arm_smccc_smc(0x84000008, 0, 0, 0, 0, 0, 0, 0, &res);
			}
			/* A refused or returned shutdown must never start the OS or repeatedly call PSCI. */
			state.lit_at = get_timer(0);
			state.dark = false;
			charge_display(true, false);
			continue;
		case RECOVER:
			do_mind_fastboot(NULL, 0, 0, NULL);
			continue;
		case BOOT:
			break;
		}
		break;
	}
	asm volatile("msr cnthctl_el2, %0; isb" :: "r"(old) : "memory");
	memset((void *)FB_BASE, 0, FB_STRIDE * FB_H);
	flush_dcache_range(FB_BASE, FB_BASE + FB_H * FB_STRIDE);
	mind_charge_panel(true);
}
#endif

int board_late_init(void)
{
	struct udevice *pmic;

	mind_serial();

	printf("MIND: reading the PMIC...\n");
	pmic = mind_pmic();
	if (pmic) {
		boot_reason = pmic_reg_read(pmic, PM_REBOOT_REASON);
#ifdef CONFIG_MIND_SD_WCN_ACCEL
		frost_power(pmic);
#else
		printf("MIND: PON reason %x, PON 0x84c %x\n", pmic_reg_read(pmic, PM_PON_REASON1),
		       pmic_reg_read(pmic, PM_PON_84C));
#endif
	} else {
		printf("MIND: PMIC not found: no keys, no reboot into fastboot\n");
	}
	env_set_ulong("mind_reason", boot_reason < 0 ? 0xff : boot_reason);
	/* A reason still 3 means the bootloader did not act on it: no automatic return then, it would loop. */
	env_set("mind_auto", pmic && boot_reason >= 0 && boot_reason != REBOOT_BOOTLOADER ? "1" : "0");
	mind_info();
	return 0;
}

static int do_mind_info(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	mind_info();
	return CMD_RET_SUCCESS;
}

U_BOOT_CMD(mind_info, 1, 0, do_mind_info, "show what U-Boot found on the phone", "");

static int do_mind_fastboot(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	struct udevice *pmic = mind_pmic();
	int ret;

#ifdef CONFIG_MIND_SD_WCN_ACCEL
	if (!mind_otg_stop())
		printf("MIND SD: OTG shutdown failed\n");
#endif
#ifdef CONFIG_MIND_SD_WCN
	radio_drop();
#endif
	if (!pmic) {
		printf("MIND: no PMIC: the reboot reason cannot be set\n");
		return CMD_RET_FAILURE;
	}
	ret = pmic_reg_write(pmic, PM_REBOOT_REASON, REBOOT_BOOTLOADER);
	printf("MIND: reboot reason written: %d, reads %d\n", ret, pmic_reg_read(pmic, PM_REBOOT_REASON));
	if (ret) {
		printf("MIND: not reset: it would come back here\n");
		return CMD_RET_FAILURE;
	}
	printf("MIND: resetting into fastboot\n");
	mdelay(500);
	sysreset_walk_halt(SYSRESET_COLD);
	return CMD_RET_FAILURE;
}

U_BOOT_CMD(mind_fastboot, 1, 0, do_mind_fastboot,
	   "write the reboot reason \"bootloader\" to the PMIC and reset", "");

/* Waits up to N seconds; returns 0 at once if Volume Down is pressed, 1 when the time is up. */
static int do_mind_countdown(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	ulong secs = argc > 1 ? dectoul(argv[1], NULL) : 30, start = get_timer(0), left, shown = ~0UL;
	struct udevice *key = NULL;

#ifdef CONFIG_MIND_SD_WCN_ACCEL
	printf("MIND SD: automatic USB role, connect OTG before boot\n");
#endif
	button_get_by_label("Volume Down", &key);
	for (;;) {
		left = secs - min(secs, get_timer(start) / 1000);
		if (left != shown && (left % 10 == 0 || left <= 5)) {
			printf("MIND: %lu s\n", left);
			shown = left;
		}
		if (!left)
			return 1;
		if (key && button_get_state(key) == BUTTON_ON) {
			printf("MIND: Volume Down\n");
			return 0;
		}
		mdelay(100);
	}
}

U_BOOT_CMD(mind_countdown, 2, 0, do_mind_countdown,
	   "wait N seconds, or less if Volume Down is pressed", "N");

/* Binds the microSD host, left disabled in the tree so that its faults come after the console. */
static int do_mind_sd(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	ofnode node = ofnode_path("/mmc@34456000");
	struct udevice *dev;
	int ret;

	if (!ofnode_valid(node))
		return CMD_RET_FAILURE;
	if (device_find_global_by_ofnode(node, &dev)) {
		ret = lists_bind_fdt(dm_root(), node, &dev, NULL, false);
		if (ret) {
			printf("MIND: the microSD host did not bind: %d\n", ret);
			return CMD_RET_FAILURE;
		}
	}
	ret = device_probe(dev);
	printf("MIND: the microSD host %s: %d\n", dev->name, ret);
	return ret ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
}

U_BOOT_CMD(mind_sd, 1, 0, do_mind_sd, "bind and probe the microSD host", "");

#ifndef CONFIG_MIND_SD_WCN
/* The value after "name=" on a line of the header, or NULL. */
static const char *ramvol_field(const char *text, const char *name)
{
	size_t n = strlen(name);
	const char *p = text;

	while (p && *p) {
		if (!strncmp(p, name, n) && p[n] == '=')
			return p + n + 1;
		p = strchr(p, '\n');
		if (p)
			p++;
	}
	return NULL;
}

/* The header's words for U-Boot, each a decimal number. */
static const char *const ramvol_words[] = { "sd", "usbhost", "gadget" };

/* MIND's volume in the ramdisk (100005-MOB-0029): found, checked by SHA-256, kept from lmb; its place in the environment. */
static int do_mind_ramvol(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	ulong from = rd_start ? rd_start : RAMDISK_WINDOW, to = rd_start ? rd_end : RAMDISK_WINDOW_END, at;
	char text[RAMVOL_HEADER + 1], hex[2 * SHA256_SUM_LEN + 1], mode[8] = "iso";
	u8 sum[SHA256_SUM_LEN];
	const char *v;
	phys_addr_t keep;
	ulong size = 0;
	int i, ret;

	env_set("mind_rv_ok", "0");
	/* A volume sent to U-Boot's own fastboot: `mind_ramvol ADDR SIZE` (hex), e.g. its buffer after `fastboot stage`. */
	if (argc == 3) {
		from = hextoul(argv[1], NULL);
		to = from + hextoul(argv[2], NULL);
	}
	if (to <= from || to - from > (128UL << 20)) {
		printf("MIND: the ramdisk %08lx..%08lx is not a range to look in\n", from, to);
		return CMD_RET_FAILURE;
	}
	for (at = from; at + RAMVOL_HEADER <= to; at += SZ_4K)
		if (!memcmp((void *)at, RAMVOL_MAGIC, strlen(RAMVOL_MAGIC)))
			break;
	if (at + RAMVOL_HEADER > to) {
		printf("MIND: no volume in the ramdisk %08lx..%08lx (%s)\n", from, to,
		       rd_start ? "named by the tree" : "the bootloader's window");
		return CMD_RET_FAILURE;
	}
	memcpy(text, (void *)at, RAMVOL_HEADER);
	text[RAMVOL_HEADER] = 0;
	v = ramvol_field(text, "size");
	if (v)
		size = simple_strtoul(v, NULL, 10);
	v = ramvol_field(text, "mode");
	if (v)
		strlcpy(mode, v, min_t(size_t, sizeof(mode), strcspn(v, "\n") + 1));
	v = ramvol_field(text, "sha256");
	if (!v || strcspn(v, "\n") != 2 * SHA256_SUM_LEN || size <= RAMVOL_HEADER || size % 512 ||
	    size > RAMVOL_MAX || at + size > to) {
		printf("MIND: the volume's header at %08lx is bad (size %lu, ramdisk to %08lx)\n", at, size, to);
		return CMD_RET_FAILURE;
	}
	printf("MIND: the volume at %08lx, %lu bytes, mode %s: checking its SHA-256...\n", at, size, mode);
	sha256_csum_wd((const unsigned char *)at + RAMVOL_HEADER, size - RAMVOL_HEADER, sum, SZ_1M);
	for (i = 0; i < SHA256_SUM_LEN; i++)
		sprintf(hex + 2 * i, "%02x", sum[i]);
	if (strncmp(v, hex, 2 * SHA256_SUM_LEN)) {
		printf("MIND: the volume's SHA-256 is %s, not %.64s: a cut write?\n", hex, v);
		return CMD_RET_FAILURE;
	}
	if (seed_bind(&boot_seed, sum, argc == 3 && at == CONFIG_FASTBOOT_BUF_ADDR &&
		      at + size == to && !strcmp(mode, "iso"))) {
		printf("MIND: Live seed does not match the staged ISO\n");
		return CMD_RET_FAILURE;
	}
	/* Kept from U-Boot's and EFI's allocations until the loader has read it; the kernel may reuse it. */
	keep = ALIGN_DOWN(at, SZ_4K);
	ret = lmb_alloc_mem(LMB_MEM_ALLOC_ADDR, 0, &keep, ALIGN(at + size, SZ_4K) - keep, LMB_NONE);
	printf("MIND: the volume's SHA-256 is right; kept from lmb: %d\n", ret);
	env_set("mind_rv_sha", hex);
	env_set_hex("mind_rv_addr", at);
	env_set_hex("mind_rv_blocks", size / 512);
	env_set("mind_rv_mode", mode);
	/* What U-Boot does before MIND, as the header asks: sd=1 the microSD, usbhost=1 USB host, gadget=N its fastboot N s. */
	for (i = 0; i < ARRAY_SIZE(ramvol_words); i++) {
		char name[24], value[12] = "0";

		v = ramvol_field(text, ramvol_words[i]);
		if (v)
			strlcpy(value, v, min_t(size_t, sizeof(value), strspn(v, "0123456789") + 1));
		snprintf(name, sizeof(name), "mind_rv_%s", ramvol_words[i]);
		env_set(name, value);
	}
	env_set("mind_rv_ok", "1");
	return CMD_RET_SUCCESS;
}

U_BOOT_CMD(mind_ramvol, 3, 0, do_mind_ramvol, "find and check MIND's volume in the bootloader's ramdisk",
	   "[ADDR SIZE]: look there instead (hex)");

/* Arms the return: the reboot reason "bootloader" is written now, so the next reset of any kind lands in fastboot. */
static int do_mind_arm(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	struct udevice *pmic = mind_pmic();
	int ret;

	if (!pmic || env_get_yesno("mind_auto") != 1) {
		printf("MIND: the return to fastboot is not armed (PMIC %s, auto %s)\n", pmic ? "found" : "missing",
		       env_get("mind_auto") ? env_get("mind_auto") : "?");
		return CMD_RET_SUCCESS;
	}
	ret = pmic_reg_write(pmic, PM_REBOOT_REASON, REBOOT_BOOTLOADER);
	printf("MIND: the next reset goes to fastboot: reason written %d, reads %d\n", ret,
	       pmic_reg_read(pmic, PM_REBOOT_REASON));
	return ret ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
}

U_BOOT_CMD(mind_arm, 1, 0, do_mind_arm, "write the reboot reason \"bootloader\" for the next reset, without a reset", "");

#endif

/* MIND-LOG 1's header, little-endian; the text follows: byte i of all ever written is at ring[i % size]. */
struct mind_log_header {
	char magic[8];
	u32 version;
	u32 header;
	u64 size;
	u64 written;
	u64 check;		/* written ^ MLOG_KEY: a torn or stale header fails it */
	char source[16];
	u32 flags;		/* MLOG_CLOSED: the writer ended before its reset */
	u32 reserved;
};

/* The ramoops range of the bootloader's tree; false without one. */
static bool mind_log_range(u64 *base, u64 *size)
{
	char nm[11];
	int i;

	for (i = 0; i < rsv_count; i++) {
		short_name(nm, rsv[i].name);
		if (!strcmp(nm, "ramoops") && rsv[i].size > MLOG_UBOOT_SIZE + SZ_64K) {
			*base = rsv[i].base;
			*size = rsv[i].size;
			return true;
		}
	}
	return false;
}

/* A valid block of at most `room` bytes at `at`, or NULL; why not in `why`. */
static struct mind_log_header *mind_log_block(ulong at, u64 room, const char **why)
{
	struct mind_log_header *h = (void *)at;

	if (memcmp(h->magic, MLOG_MAGIC, 8))
		*why = "no MIND-LOG header";
	else if (h->version != 1 || h->header != MLOG_HEADER)
		*why = "another version";
	else if (!h->size || h->size > room - MLOG_HEADER)
		*why = "a ring larger than its range";
	else if ((h->written ^ MLOG_KEY) != h->check)
		*why = "a torn header";
	else
		return h;
	return NULL;
}

#ifndef CONFIG_MIND_SD_WCN
/* Appends the block's text, oldest byte first, at `out`; returns the bytes written. */
static ulong mind_log_text(const struct mind_log_header *h, char *out, ulong room)
{
	const char *ring = (const char *)h + MLOG_HEADER;
	u64 kept = min(h->written, h->size), first = h->written - kept, i;
	ulong n;

	n = snprintf(out, room, "=== MIND-LOG %.16s: %llu bytes written, %llu kept%s ===\n", h->source,
		     h->written, kept, h->flags & MLOG_CLOSED ? ", closed" : ", not closed (a crash, a hang or a cut)");
	n = min(n, room);
	for (i = first; i < h->written && n < room; i++)
		out[n++] = ring[i % h->size];
	if (n < room && n && out[n - 1] != '\n')
		out[n++] = '\n';
	return n;
}

#endif

/* U-Boot's block: a few facts and the console record, as it stands, without draining it. */
static void mind_log_keep(ulong at)
{
	struct mind_log_header *h = (void *)at;
	char *ring = (char *)at + MLOG_HEADER, *p;
	struct membuf *mb = (struct membuf *)&gd->console_out;
	ulong room = MLOG_UBOOT_SIZE - MLOG_HEADER, n;

	memset(h, 0, MLOG_HEADER);
	n = snprintf(ring, room, "%s\nkept at %lu ms before MIND: volume sha256 %s, reason at start %d, auto %s\n",
		     version_string, get_timer(0), env_get("mind_rv_sha") ? env_get("mind_rv_sha") : "?", boot_reason,
		     env_get("mind_auto") ? env_get("mind_auto") : "?");
	for (p = mb->tail; mb->start && p != mb->head && n < room; ) {
		ring[n++] = *p++;
		if (p == mb->end)
			p = mb->start;
	}
	memcpy(h->magic, MLOG_MAGIC, 8);
	h->version = 1;
	h->header = MLOG_HEADER;
	h->size = room;
	h->written = n;
	h->check = n ^ MLOG_KEY;
	strlcpy(h->source, "u-boot", sizeof(h->source));
	h->flags = MLOG_CLOSED;
	flush_dcache_range(at, at + MLOG_UBOOT_SIZE);
}

/* MIND's log across a warm reset (100005-MOB-0031): keep, show, stage for `fastboot get_staged`, clear. */
static int do_mind_log(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	const char *op = argc > 1 ? argv[1] : "show", *why = "";
	u64 base, size;
	ulong blocks[2], rooms[2], i;
#ifndef CONFIG_MIND_SD_WCN
	ulong n = 0;
	char *out = (char *)CONFIG_FASTBOOT_BUF_ADDR;
#endif
	int found = 0;

	if (!mind_log_range(&base, &size)) {
		printf("MIND: no ramoops range in the bootloader's tree: no log across a reset\n");
		return CMD_RET_FAILURE;
	}
	blocks[0] = base;
	rooms[0] = size - MLOG_UBOOT_SIZE;
	blocks[1] = base + size - MLOG_UBOOT_SIZE;
	rooms[1] = MLOG_UBOOT_SIZE;
	if (!strcmp(op, "keep") || !strcmp(op, "clear")) {
		/* MIND's header cleared: a run that writes nothing never shows an older run's lines. */
		memset((void *)blocks[0], 0, MLOG_HEADER);
		flush_dcache_range(blocks[0], blocks[0] + MLOG_HEADER);
		if (!strcmp(op, "keep")) {
			mind_log_keep(blocks[1]);
		} else {
			memset((void *)blocks[1], 0, MLOG_HEADER);
			flush_dcache_range(blocks[1], blocks[1] + MLOG_HEADER);
		}
		printf("MIND: log %s at %09llx +%llx\n", op, base, size);
		return CMD_RET_SUCCESS;
	}
	if (strcmp(op, "show") && (IS_ENABLED(CONFIG_MIND_SD_WCN) || strcmp(op, "stage")))
		return CMD_RET_USAGE;
	/* U-Boot's block first, of the boot that started MIND, then MIND's lines. */
	for (i = 2; i-- > 0; ) {
		struct mind_log_header *h = mind_log_block(blocks[i], rooms[i], &why);

		if (!h) {
			printf("MIND: log %s at %09lx: %s\n", i ? "u-boot" : "mind", blocks[i], why);
			continue;
		}
		found++;
		printf("MIND: log %.16s at %09lx: %llu bytes written, ring %llu, %s\n", h->source, blocks[i],
		       h->written, h->size, h->flags & MLOG_CLOSED ? "closed" : "not closed");
#ifndef CONFIG_MIND_SD_WCN
		if (!strcmp(op, "stage"))
			n += mind_log_text(h, out + n, CONFIG_FASTBOOT_BUF_SIZE - n);
#endif
	}
#ifndef CONFIG_MIND_SD_WCN
	if (!strcmp(op, "stage")) {
		env_set_hex("fastboot_upload_size", n);
		printf("MIND: %lu bytes staged at %p for `fastboot get_staged`\n", n, out);
	}
#endif
	return found ? CMD_RET_SUCCESS : CMD_RET_FAILURE;
}

U_BOOT_CMD(mind_log, 2, 0, do_mind_log, "MIND's log kept across a warm reset (MIND-LOG 1 in the ramoops range)",
	   "keep: U-Boot's facts and console into its block, MIND's header cleared\n"
	   "mind_log show: what the blocks hold\n"
	   "mind_log stage: their text into the fastboot buffer, for `fastboot get_staged FILE`\n"
	   "mind_log clear: both headers cleared");
