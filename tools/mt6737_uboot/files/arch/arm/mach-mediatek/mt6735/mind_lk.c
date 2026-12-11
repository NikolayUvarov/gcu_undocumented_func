// SPDX-License-Identifier: GPL-2.0
/*
 * MIND Core: U-Boot on the X-Prime A15 Max (MT6737M), started from RAM after LK (100005-MOB-0026).
 * LK left clocks, DRAM, the PMIC wrapper and the display running; its device tree at 0x4E000000
 * gives the memory, the reserved ranges and the framebuffer. Coloured marks on the screen tell
 * how far U-Boot got before its video console took over: 0 the A32 stub (white), 1 its A64 trampoline (orange),
 * 2 U-Boot's first instruction (yellow, mind_entry.S), 3 C code before driver model (lime), 4 driver model bound
 * (green), 5 relocated (cyan), 6 memory map set (blue), 7 MMC hosts probed (magenta). A red bar: U-Boot hung.
 */

#include <cpu_func.h>
#include <efi_loader.h>
#include <event.h>
#include <init.h>
#include <lmb.h>
#include <asm/global_data.h>
#include <asm/io.h>
#include <asm/system.h>
#include <linux/libfdt.h>
#include <linux/sizes.h>
#include <asm/unaligned.h>
#include <time.h>

DECLARE_GLOBAL_DATA_PTR;

/* Where LK leaves its device tree (the boot image's tags address). */
#define LK_FDT_ADDR		0x4E000000UL
/* LK mt6735's framebuffer when its tree does not say: seen on the tablet 2026-12-12. */
#define LK_FB_DEFAULT		0xBF210000UL
#define FB_W			800
#define FB_H			1280
#define FB_PITCH_PX		800
/* DRAM: 2 GiB from 0x40000000; nothing above is RAM. */
#define DRAM_START		0x40000000UL
#define DRAM_END		0xC0000000UL
/* The ATF of mt6735 (Linux 3.18 trees: atf-reserved-memory@43000000), kept out even if LK's tree misses it. */
#define ATF_BASE		0x43000000UL
#define ATF_SIZE		SZ_1M
/* TOPRGU, as LK's mtk_wdt_disable stops it. */
#define WDT_MODE		0x10212000UL
#define WDT_RESTART		0x10212008UL

#define MAX_RANGES		8

struct mind_range {
	u64 base;
	u64 size;
};

/* In .data, so the values found before relocation are copied with the image. */
static struct mind_range mem_ranges[MAX_RANGES] __section(".data");
static int mem_count __section(".data");
static int mem_from_lk __section(".data");
static ulong fb_base __section(".data") = LK_FB_DEFAULT;

static const void *lk_fdt(void)
{
	const void *fdt = (const void *)LK_FDT_ADDR;

	return fdt_check_header(fdt) == 0 ? fdt : NULL;
}

/* Draws mark number n (0..7) in the bottom row, at y 1180 (FB_H - 100). */
void mind_mark(int n, u32 colour)
{
	ulong x0 = 16 + n * 88, y0 = FB_H - 100;
	ulong x, y;

	for (y = y0; y < y0 + 64; y++) {
		u32 *row = (u32 *)(fb_base + y * FB_PITCH_PX * 4);

		for (x = x0; x < x0 + 72 && x < FB_W; x++)
			writel(colour, &row[x]);
	}
	flush_dcache_range(fb_base + y0 * FB_PITCH_PX * 4, fb_base + (y0 + 64) * FB_PITCH_PX * 4);
}

static u64 read_cells(const fdt32_t *p, int cells)
{
	u64 v = 0;

	while (cells--)
		v = (v << 32) | fdt32_to_cpu(*p++);
	return v;
}

/* Reads LK's /memory ranges, clipped to DRAM; with no tree, 1 GiB from 0x40000000. */
static void read_lk_memory(void)
{
	const void *fdt = lk_fdt();
	int node, len, ac, sc, i;
	const fdt32_t *reg;

	mem_count = 0;
	if (fdt) {
		const fdt32_t *v;

		ac = fdt_address_cells(fdt, 0);
		sc = fdt_size_cells(fdt, 0);
		node = fdt_path_offset(fdt, "/memory");
		reg = node >= 0 ? fdt_getprop(fdt, node, "reg", &len) : NULL;
		for (i = 0; reg && i + (ac + sc) * 4 <= len && mem_count < MAX_RANGES; i += (ac + sc) * 4) {
			u64 base = read_cells(reg + i / 4, ac);
			u64 size = read_cells(reg + i / 4 + ac, sc);
			u64 end = base + size;

			if (base < DRAM_START)
				base = DRAM_START;
			if (end > DRAM_END)
				end = DRAM_END;
			if (end <= base)
				continue;
			mem_ranges[mem_count].base = base;
			mem_ranges[mem_count].size = end - base;
			mem_count++;
		}
		/* atag,videolfb: u64 fb_base, u32 found, fps, vram, then the LCM's name (LK mt6735). */
		node = fdt_path_offset(fdt, "/chosen");
		v = node >= 0 ? fdt_getprop(fdt, node, "atag,videolfb", &len) : NULL;
		if (v && len >= 20) {
			const u8 *b = (const u8 *)v;
			u64 fb = get_unaligned_le64(b);

			if (fb >= DRAM_START && fb + FB_PITCH_PX * 4 * FB_H <= DRAM_END)
				fb_base = fb;
		}
	}
	mem_from_lk = mem_count > 0;
	if (!mem_count) {
		mem_ranges[0].base = DRAM_START;
		mem_ranges[0].size = SZ_1G;
		mem_count = 1;
	}
}

/* The first C code, before driver model binds the tree. */
int mach_cpu_init(void)
{
	mind_mark(3, 0xFF80FF00);	/* lime */
	return 0;
}

/* bootstage_error (hang, panic, an exception) paints a red bar above the marks. */
void show_boot_progress(int val)
{
	ulong x, y;

	if (val >= 0)
		return;
	for (y = FB_H - 160; y < FB_H - 120; y++)
		for (x = 0; x < FB_W; x++)
			writel(0xFFE00000, fb_base + (y * FB_PITCH_PX + x) * 4);
	flush_dcache_range(fb_base + (FB_H - 160) * FB_PITCH_PX * 4, fb_base + (FB_H - 120) * FB_PITCH_PX * 4);
}

int board_early_init_f(void)
{
	u32 v;

	/* The stub stopped the watchdog; stop it again in case another loader started U-Boot. */
	writel(0x1971, WDT_RESTART);
	v = readl(WDT_MODE);
	writel((v & ~1u) | 0x22000000u, WDT_MODE);

	read_lk_memory();
	mind_mark(4, 0xFF00C000);	/* green: driver model bound */
	return 0;
}

int dram_init(void)
{
	if (!mem_count)
		read_lk_memory();
	/* U-Boot relocates into the first range; the others are given to EFI as banks. */
	gd->ram_base = mem_ranges[0].base;
	gd->ram_size = mem_ranges[0].size;
	return 0;
}

int dram_init_banksize(void)
{
	int i;

	for (i = 0; i < CONFIG_NR_DRAM_BANKS; i++) {
		gd->bd->bi_dram[i].start = i < mem_count ? mem_ranges[i].base : 0;
		gd->bd->bi_dram[i].size = i < mem_count ? mem_ranges[i].size : 0;
	}
	return 0;
}

/* The top of the first range, below any range LK's tree reserves near it. */
phys_addr_t board_get_usable_ram_top(phys_size_t total_size)
{
	const void *fdt = lk_fdt();
	phys_addr_t top = gd->ram_base + gd->ram_size;
	int rsv, node, len, ac, sc;

	if (!fdt)
		return top;
	ac = fdt_address_cells(fdt, 0);
	sc = fdt_size_cells(fdt, 0);
	rsv = fdt_path_offset(fdt, "/reserved-memory");
	if (rsv < 0)
		return top;
	fdt_for_each_subnode(node, fdt, rsv) {
		const fdt32_t *reg = fdt_getprop(fdt, node, "reg", &len);
		u64 base, size;

		if (!reg || len < (ac + sc) * 4)
			continue;
		base = read_cells(reg, ac);
		size = read_cells(reg + ac, sc);
		if (base < top && base + size > top - SZ_256M && base >= gd->ram_base + SZ_256M)
			top = base & ~(SZ_2M - 1);
	}
	return top;
}

int board_init(void)
{
	mind_mark(5, 0xFF00FFFF);	/* cyan: relocated, driver model up */
	return 0;
}

static void reserve_range(const char *name, u64 base, u64 size)
{
	long ret = lmb_reserve(base, size, LMB_NOMAP);
	efi_status_t eret = EFI_SUCCESS;

	/* EFI's map says reserved whatever lmb holds there, so the OS never takes it after ExitBootServices. */
	if (IS_ENABLED(CONFIG_EFI_LOADER))
		eret = efi_add_memory_map(base, size, EFI_RESERVED_MEMORY_TYPE);
	printf("MIND: reserved %-28s %010llx +%09llx lmb %ld efi %lu\n", name, base, size, ret,
	       (ulong)(eret & ~EFI_ERROR_MASK));
}

/* Keeps EFI and U-Boot out of what LK's tree reserves, and the ATF's range. */
int board_early_init_r(void)
{
	const void *fdt = lk_fdt();
	int rsv, node, len, ac, sc, atf = 0;

	mind_mark(6, 0xFF4080FF);	/* blue: memory map set, the MMC hosts next */
	if (fdt) {
		ac = fdt_address_cells(fdt, 0);
		sc = fdt_size_cells(fdt, 0);
		rsv = fdt_path_offset(fdt, "/reserved-memory");
		if (rsv >= 0) {
			int rac = fdt_address_cells(fdt, rsv), rsc = fdt_size_cells(fdt, rsv);

			if (rac > 0)
				ac = rac;
			if (rsc > 0)
				sc = rsc;
			fdt_for_each_subnode(node, fdt, rsv) {
				const fdt32_t *reg = fdt_getprop(fdt, node, "reg", &len);
				int j;

				for (j = 0; reg && (j + ac + sc) * 4 <= len; j += ac + sc) {
					u64 base = read_cells(reg + j, ac);
					u64 size = read_cells(reg + j + ac, sc);

					if (!size || base >= DRAM_END || base + size <= DRAM_START)
						continue;
					if (base <= ATF_BASE && base + size > ATF_BASE)
						atf = 1;
					reserve_range(fdt_get_name(fdt, node, NULL), base, size);
				}
			}
		}
	}
	if (!atf)
		reserve_range("atf (assumed, mt6735)", ATF_BASE, ATF_SIZE);
	return 0;
}

static int mind_after_mmc(void)
{
	mind_mark(7, 0xFFFF00FF);	/* magenta: the MMC hosts probed, the console next */
	return 0;
}
EVENT_SPY_SIMPLE(EVT_SETTINGS_R, mind_after_mmc);

/* topckgen CLK_CFG_7 and pericfg PDN0: the MSDC muxes LK set and their gates (MT6735 clock tree). */
#define TOP_CLK_CFG_7		0x10210070UL
#define PERI_PDN0_CLR		0x10002010UL
#define PERI_PDN0_STA		0x10002018UL

/* Each mux input's rate: MAINPLL 1092 MHz, UNIVPLL 1248 MHz and MSDCPLL 800 MHz, as MT6735's preloader sets them. */
static const ulong msdc30_0_rates[] = {
	26000000, 800000000, 400000000, 200000000, 182000000, 136500000, 156000000, 416000000, 48000000, 91000000,
};

static const ulong msdc30_1_rates[] = {
	26000000, 208000000, 200000000, 182000000, 136500000, 156000000, 48000000, 91000000,
};

ulong mind_msdc_clock(int msdc)
{
	u32 cfg = readl(TOP_CLK_CFG_7);
	u32 sel, mux_gate, peri_bit;
	ulong rate;

	if (msdc == 0) {
		sel = cfg & 0xf;
		mux_gate = BIT(7);
		peri_bit = BIT(13);
		rate = sel < ARRAY_SIZE(msdc30_0_rates) ? msdc30_0_rates[sel] : 0;
	} else if (msdc == 1) {
		sel = (cfg >> 8) & 0x7;
		mux_gate = BIT(15);
		peri_bit = BIT(14);
		rate = msdc30_1_rates[sel];
	} else {
		return 0;
	}
	printf("MIND: MSDC%d source: mux %u, %lu Hz%s%s\n", msdc, sel, rate,
	       cfg & mux_gate ? ", mux gate opened" : "",
	       readl(PERI_PDN0_STA) & peri_bit ? ", bus gate opened" : "");
	/* Opened as the port's clock driver would: the mux's power-down bit cleared, the bus gate's clear bit set. */
	if (cfg & mux_gate)
		writel(cfg & ~mux_gate, TOP_CLK_CFG_7);
	writel(peri_bit, PERI_PDN0_CLR);
	if (!rate)
		rate = 26000000;
	return rate;
}

static const char *el_name(void)
{
	switch (current_el()) {
	case 3: return "EL3";
	case 2: return "EL2";
	case 1: return "EL1";
	default: return "EL0";
	}
}

int board_late_init(void)
{
	const void *fdt = lk_fdt();
	int i;

	printf("\nMIND Core: U-Boot on the X-Prime A15 Max (100005-MOB-0026), from RAM, at %s\n", el_name());
	printf("MIND: LK's tree at %08lx: %s\n", LK_FDT_ADDR, fdt ? "found" : "NOT FOUND (defaults used)");
	if (fdt) {
		int node = fdt_path_offset(fdt, "/chosen");
		const char *args = node >= 0 ? fdt_getprop(fdt, node, "bootargs", NULL) : NULL;

		if (args)
			printf("MIND: LK's bootargs: %.300s\n", args);
	}
	for (i = 0; i < mem_count; i++)
		printf("MIND: memory %s %010llx +%09llx\n", mem_from_lk ? "(LK)" : "(default)",
		       mem_ranges[i].base, mem_ranges[i].size);
	printf("MIND: framebuffer %08lx, 800x1280, pitch 3200, x8r8g8b8%s\n", fb_base,
	       fb_base == LK_FB_DEFAULT ? "" : " (NOT the console's 0xBF210000)");
	printf("MIND: U-Boot at %08lx, top of its RAM %08lx; CNTFRQ %lu Hz\n", gd->relocaddr,
	       (ulong)gd->ram_top, (ulong)get_tbclk());
	return 0;
}
