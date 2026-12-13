/* MT6737 first-light probe: draws into the framebuffer LK leaves, found through the DTB LK passes. */
#include <stdint.h>
#include "font.h"

typedef uintptr_t uptr;

/* Variants, as the start code passes them. */
#define VARIANT_A32 1
#define VARIANT_A64 2
#define VARIANT_STUB 3

/* The panel and LK's framebuffer geometry (LK mt6735: 32-bit pixels, pitch aligned to 32 pixels). */
#define SCREEN_W 800
#define SCREEN_H 1280
#define PITCH_PX ((SCREEN_W + 31) & ~31)
#define FB_PAGE_BYTES ((uint32_t)PITCH_PX * SCREEN_H * 4)
#define DAL_BYTES ((uint32_t)SCREEN_W * SCREEN_H * 2 + 4096)
#define MAX_PAGES 4

/* DRAM on this tablet: 2 GiB from 0x40000000. */
#define DRAM_BASE 0x40000000ull
#define DRAM_END 0xC0000000ull

/* MT6735 registers: the watchdog (TOPRGU) and the keypad, as LK's platform headers give them. */
#define TOPRGU_BASE 0x10212000u
#define WDT_MODE (TOPRGU_BASE + 0x00)
#define WDT_RESTART (TOPRGU_BASE + 0x08)
#define KP_MEM1 0x10003004u

/* The argument the A32 stub passes in x1 so the A64 code knows how it was entered. */
#define STUB_MAGIC 0x4D494E44u

/* Colours as 32-bit words; the screen tells which byte is red. */
#define C_WHITE 0xFFFFFFFFu
#define C_BLACK 0xFF000000u
#define C_W1 0xFFFF0000u
#define C_W2 0xFF00FF00u
#define C_W3 0xFF0000FFu
#define C_GREEN 0xFF00A000u
#define C_BLUE_W3 0xFF0000C0u
#define C_GREY 0xFF404040u
#define C_FAIL 0xFFC00000u

/* Text cells: the 5x7 font at scale 3 in an 18x27 cell. */
#define SCALE 3
#define CELL_W (6 * SCALE)
#define CELL_H (9 * SCALE)
#define TEXT_X 16
#define TEXT_Y0 40

struct cpu_state {
	uint32_t mode;    /* A32: CPSR; A64: CurrentEL */
	uint32_t sctlr;
	uint32_t midr;
};

struct fdt_info {
	int valid;
	uint32_t totalsize;
	int has_videolfb;
	uint64_t fb_base;
	uint32_t lcm_found;
	uint32_t fps;
	uint32_t vram;
	char lcmname[40];
	int has_memory;
	uint64_t mem_base;
	uint64_t mem_size;
	char lcm_arg[40];
	int has_bootargs;
	uint32_t n_mem;
	uint64_t mem[4][2];
	uint32_t n_rsv;
	uint64_t rsv[8][2];
	char rsv_name[8][20];
};

void *memset(void *d, int c, unsigned long n);
void *memcpy(void *d, const void *s, unsigned long n);
void probe_main(uptr dtb, uptr arg, uint32_t variant);
void probe_smc_returned(uptr dtb, uptr ret);

static volatile uint32_t *g_fb;
static uint32_t g_pages;
static uint32_t g_bg;
static int g_line;

/* The compiler may call these; no libc here. */
void *memset(void *d, int c, unsigned long n)
{
	unsigned char *p = d;
	while (n--)
		*p++ = (unsigned char)c;
	return d;
}

void *memcpy(void *d, const void *s, unsigned long n)
{
	unsigned char *p = d;
	const unsigned char *q = s;
	while (n--)
		*p++ = *q++;
	return d;
}

static inline uint32_t rd32(uptr a) { return *(volatile uint32_t *)a; }
static inline void wr32(uptr a, uint32_t v) { *(volatile uint32_t *)a = v; }
static inline uint16_t rd16(uptr a) { return *(volatile uint16_t *)a; }

/* Byte-wise loads: MMU off means device memory, where unaligned access faults. */
static uint32_t be32(const uint8_t *p)
{
	return ((uint32_t)p[0] << 24) | ((uint32_t)p[1] << 16) | ((uint32_t)p[2] << 8) | p[3];
}

static uint32_t le32(const uint8_t *p)
{
	return ((uint32_t)p[3] << 24) | ((uint32_t)p[2] << 16) | ((uint32_t)p[1] << 8) | p[0];
}

static int str_eq(const char *a, const char *b)
{
	while (*a && *a == *b) {
		a++;
		b++;
	}
	return *a == *b;
}

static int str_starts(const char *s, const char *prefix)
{
	while (*prefix) {
		if (*s++ != *prefix++)
			return 0;
	}
	return 1;
}

static uint32_t str_len(const char *s)
{
	uint32_t n = 0;
	while (s[n])
		n++;
	return n;
}

static void str_copy(char *dst, const char *src, uint32_t max, char stop)
{
	uint32_t i = 0;
	while (i + 1 < max && src[i] && src[i] != stop) {
		dst[i] = src[i];
		i++;
	}
	dst[i] = 0;
}

static uint64_t read_cells(const uint8_t *p, uint32_t cells)
{
	uint64_t v = 0;
	uint32_t i;
	for (i = 0; i < cells; i++)
		v = (v << 32) | be32(p + 4 * i);
	return v;
}

/* Walks the flattened tree for /chosen's atag,videolfb and bootargs, and the memory node's reg. */
static void fdt_scan(const uint8_t *fdt, struct fdt_info *fi)
{
	uint32_t off_struct, off_strings, size_struct, version;
	const uint8_t *p, *end;
	int depth = 0, in_chosen = 0, in_memory = 0, in_rsv = 0;
	const char *node_name = "";
	uint32_t addr_cells = 2, size_cells = 2;

	memset(fi, 0, sizeof(*fi));
	if (!fdt || (uptr)fdt < DRAM_BASE || (uptr)fdt >= DRAM_END || ((uptr)fdt & 3))
		return;
	if (be32(fdt) != 0xD00DFEEDu)
		return;
	fi->totalsize = be32(fdt + 4);
	off_struct = be32(fdt + 8);
	off_strings = be32(fdt + 12);
	version = be32(fdt + 20);
	size_struct = version >= 17 ? be32(fdt + 36) : fi->totalsize - off_struct;
	if (fi->totalsize > 0x200000 || off_struct >= fi->totalsize || off_strings >= fi->totalsize)
		return;
	fi->valid = 1;
	p = fdt + off_struct;
	end = p + size_struct;

	while (p + 4 <= end) {
		uint32_t tag = be32(p);
		p += 4;
		if (tag == 1) {
			const char *name = (const char *)p;
			p += (str_len(name) + 1 + 3) & ~3u;
			depth++;
			if (depth == 2) {
				in_chosen = str_eq(name, "chosen");
				in_memory = str_starts(name, "memory");
				in_rsv = str_eq(name, "reserved-memory");
			}
			if (depth == 3)
				node_name = name;
		} else if (tag == 2) {
			if (depth == 2)
				in_chosen = in_memory = in_rsv = 0;
			depth--;
		} else if (tag == 3) {
			uint32_t len = be32(p);
			const char *pname = (const char *)(fdt + off_strings + be32(p + 4));
			const uint8_t *val = p + 8;
			p += 8 + ((len + 3) & ~3u);
			if (depth == 1 && len == 4 && str_eq(pname, "#address-cells"))
				addr_cells = be32(val);
			else if (depth == 1 && len == 4 && str_eq(pname, "#size-cells"))
				size_cells = be32(val);
			else if (depth == 2 && in_chosen && str_eq(pname, "atag,videolfb") && len >= 20) {
				fi->has_videolfb = 1;
				fi->fb_base = le32(val) | ((uint64_t)le32(val + 4) << 32);
				fi->lcm_found = le32(val + 8);
				fi->fps = le32(val + 12);
				fi->vram = le32(val + 16);
				if (len > 20) {
					char tmp[40];
					uint32_t i, n = len - 20 < sizeof(tmp) - 1 ? len - 20 : sizeof(tmp) - 1;
					for (i = 0; i < n; i++)
						tmp[i] = (char)val[20 + i];
					tmp[n] = 0;
					str_copy(fi->lcmname, tmp, sizeof(fi->lcmname), 0);
				}
			} else if (depth == 2 && in_chosen && str_eq(pname, "bootargs")) {
				const char *s = (const char *)val;
				uint32_t i;
				fi->has_bootargs = 1;
				for (i = 0; i + 4 < len && s[i]; i++) {
					if (str_starts(s + i, "lcm=")) {
						str_copy(fi->lcm_arg, s + i, sizeof(fi->lcm_arg), ' ');
						break;
					}
				}
			} else if (depth == 2 && in_memory && str_eq(pname, "reg")) {
				uint32_t stride = 4 * (addr_cells + size_cells);
				if (addr_cells >= 1 && addr_cells <= 2 && size_cells >= 1 && size_cells <= 2 && len >= stride) {
					/* The last range: LK puts the framebuffer right after it. */
					const uint8_t *r = val + (len / stride - 1) * stride;
					uint32_t k;
					fi->has_memory = 1;
					fi->mem_base = read_cells(r, addr_cells);
					fi->mem_size = read_cells(r + 4 * addr_cells, size_cells);
					for (k = 0; k < len / stride && fi->n_mem < 4; k++, fi->n_mem++) {
						fi->mem[fi->n_mem][0] = read_cells(val + k * stride, addr_cells);
						fi->mem[fi->n_mem][1] = read_cells(val + k * stride + 4 * addr_cells, size_cells);
					}
				}
			} else if (depth == 3 && in_rsv && str_eq(pname, "reg") && fi->n_rsv < 8) {
				/* reserved-memory's children: the cells of the root, as LK's trees set them. */
				uint32_t stride = 4 * (addr_cells + size_cells);
				if (addr_cells >= 1 && addr_cells <= 2 && size_cells >= 1 && size_cells <= 2 && len >= stride) {
					fi->rsv[fi->n_rsv][0] = read_cells(val, addr_cells);
					fi->rsv[fi->n_rsv][1] = read_cells(val + 4 * addr_cells, size_cells);
					str_copy(fi->rsv_name[fi->n_rsv], node_name, sizeof(fi->rsv_name[0]), '@');
					fi->n_rsv++;
				}
			}
		} else if (tag == 4) {
			continue;
		} else {
			break;
		}
	}
}

/* Drawing: every framebuffer page gets the same picture, so whichever one is scanned out shows it. */
static void fill_rect(int x, int y, int w, int h, uint32_t c)
{
	uint32_t page;
	int i, j;
	if (!g_fb || x < 0 || y < 0 || x + w > SCREEN_W || y + h > SCREEN_H)
		return;
	for (page = 0; page < g_pages; page++) {
		volatile uint32_t *base = g_fb + page * (FB_PAGE_BYTES / 4);
		for (j = y; j < y + h; j++) {
			volatile uint32_t *row = base + (uint32_t)j * PITCH_PX;
			for (i = x; i < x + w; i++)
				row[i] = c;
		}
	}
}

static void draw_char(int x, int y, char ch, uint32_t fg)
{
	uint32_t idx = 0, i;
	int r, c;
	if (ch >= 'a' && ch <= 'z')
		ch = (char)(ch - 'a' + 'A');
	for (i = 0; font_chars[i]; i++) {
		if (font_chars[i] == ch) {
			idx = i;
			break;
		}
	}
	if (!font_chars[i] && ch != ' ')
		idx = 47; /* '?' */
	fill_rect(x, y, CELL_W, CELL_H, g_bg);
	for (r = 0; r < 7; r++) {
		for (c = 0; c < 5; c++) {
			if (font_rows[idx][r] & (0x10 >> c))
				fill_rect(x + SCALE + c * SCALE, y + SCALE + r * SCALE, SCALE, SCALE, fg);
		}
	}
}

static void draw_text(int x, int y, const char *s, uint32_t fg)
{
	while (*s && x + CELL_W <= SCREEN_W) {
		draw_char(x, y, *s++, fg);
		x += CELL_W;
	}
}

/* A tiny string builder for the lines on screen. */
struct line {
	char buf[48];
	uint32_t n;
};

static void l_reset(struct line *l)
{
	l->n = 0;
	l->buf[0] = 0;
}

static void l_str(struct line *l, const char *s)
{
	while (*s && l->n + 1 < sizeof(l->buf))
		l->buf[l->n++] = *s++;
	l->buf[l->n] = 0;
}

static void l_hex(struct line *l, uint64_t v, int digits)
{
	static const char hex[] = "0123456789ABCDEF";
	int i;
	for (i = digits - 1; i >= 0; i--) {
		if (l->n + 1 < sizeof(l->buf))
			l->buf[l->n++] = hex[(v >> (4 * i)) & 0xF];
	}
	l->buf[l->n] = 0;
}

static void l_dec(struct line *l, uint32_t v)
{
	static const uint32_t pow10[] = {1000000000u, 100000000u, 10000000u, 1000000u, 100000u,
					 10000u, 1000u, 100u, 10u, 1u};
	int i, started = 0;
	for (i = 0; i < 10; i++) {
		char d = '0';
		while (v >= pow10[i]) {
			v -= pow10[i];
			d++;
		}
		if (d != '0' || started || i == 9) {
			started = 1;
			if (l->n + 1 < sizeof(l->buf))
				l->buf[l->n++] = d;
		}
	}
	l->buf[l->n] = 0;
}

static void l_emit(struct line *l, uint32_t fg)
{
	draw_text(TEXT_X, TEXT_Y0 + g_line * CELL_H, l->buf, fg);
	g_line++;
	l_reset(l);
}

static void read_cpu(struct cpu_state *cs)
{
#if defined(__aarch64__)
	uint64_t el, sctlr, midr;
	__asm__ volatile("mrs %0, CurrentEL" : "=r"(el));
	__asm__ volatile("mrs %0, midr_el1" : "=r"(midr));
	if (((el >> 2) & 3) == 2)
		__asm__ volatile("mrs %0, sctlr_el2" : "=r"(sctlr));
	else
		__asm__ volatile("mrs %0, sctlr_el1" : "=r"(sctlr));
	cs->mode = (uint32_t)((el >> 2) & 3);
	cs->sctlr = (uint32_t)sctlr;
	cs->midr = (uint32_t)midr;
#else
	uint32_t cpsr, sctlr, midr;
	__asm__ volatile("mrs %0, cpsr" : "=r"(cpsr));
	__asm__ volatile("mrc p15, 0, %0, c1, c0, 0" : "=r"(sctlr));
	__asm__ volatile("mrc p15, 0, %0, c0, c0, 0" : "=r"(midr));
	cs->mode = cpsr;
	cs->sctlr = sctlr;
	cs->midr = midr;
#endif
}

static const char *a32_mode_name(uint32_t cpsr)
{
	switch (cpsr & 0x1F) {
	case 0x10: return "USR";
	case 0x11: return "FIQ";
	case 0x12: return "IRQ";
	case 0x13: return "SVC";
	case 0x16: return "MON";
	case 0x17: return "ABT";
	case 0x1A: return "HYP";
	case 0x1B: return "UND";
	case 0x1F: return "SYS";
	default: return "???";
	}
}

/* Stops the watchdog LK leaves running, so the picture stays (LK's mtk_wdt_disable). */
static void wdt_stop(void)
{
	uint32_t v;
	wr32(WDT_RESTART, 0x1971);
	v = rd32(WDT_MODE);
	v &= ~1u;
	v |= 0x22000000u;
	wr32(WDT_MODE, v);
}

/* Picks the framebuffer: LK's atag,videolfb first, else the end of the last memory range. */
static int choose_fb(const struct fdt_info *fi, uint64_t *fb, uint32_t *pages, const char **how)
{
	uint64_t base = 0, limit = DRAM_END;
	uint32_t n = 3;

	if (fi->has_videolfb && fi->fb_base) {
		base = fi->fb_base;
		*how = "VIDEOLFB";
	} else if (fi->has_memory && fi->mem_size) {
		base = fi->mem_base + fi->mem_size;
		*how = "END OF MEMORY";
	} else {
		*how = "NONE";
		return 0;
	}
	if (fi->vram >= FB_PAGE_BYTES + DAL_BYTES) {
		uint32_t left = fi->vram - DAL_BYTES;
		n = 0;
		while (left >= FB_PAGE_BYTES && n < MAX_PAGES) {
			left -= FB_PAGE_BYTES;
			n++;
		}
	}
	if (base < DRAM_BASE || (base & 3))
		return 0;
	while (n > 1 && base + (uint64_t)n * FB_PAGE_BYTES > limit)
		n--;
	if (base + FB_PAGE_BYTES > limit)
		return 0;
	*fb = base;
	*pages = n;
	return 1;
}

static uint32_t variant_colour(uint32_t variant)
{
	if (variant == VARIANT_A64)
		return C_GREEN;
	if (variant == VARIANT_A32)
		return C_BLUE_W3;
	return C_GREY;
}

static const char *variant_title(uint32_t variant, uptr arg)
{
	if (variant == VARIANT_A64)
		return arg == STUB_MAGIC ? "AARCH64 (GREEN), ENTERED BY OUR A32 STUB" : "AARCH64 (GREEN), ENTERED BY LK";
	if (variant == VARIANT_A32)
		return "AARCH32 (BLUE)";
	return "A32 STUB: SWITCHING TO AARCH64...";
}

static void draw_frame(uint32_t variant, uptr dtb, uptr arg, const struct fdt_info *fi,
		       const struct cpu_state *cs, uint64_t fb, const char *how)
{
	struct line l;
	int bar_y, i;

	g_line = 0;
	l_reset(&l);
	fill_rect(0, 0, SCREEN_W, SCREEN_H, g_bg);

	/* Corner markers show the orientation and that the pitch is right. */
	fill_rect(0, 0, 24, 24, C_WHITE);
	fill_rect(SCREEN_W - 24, 0, 24, 24, C_WHITE);
	fill_rect(0, SCREEN_H - 24, 24, 24, C_WHITE);
	fill_rect(SCREEN_W - 48, SCREEN_H - 48, 48, 48, C_WHITE);

	l_str(&l, "MIND CORE MT6737 PROBE 100005-MOB-0026");
	l_emit(&l, C_WHITE);
	l_str(&l, variant_title(variant, arg));
	l_emit(&l, C_WHITE);
	g_line++;

	if (variant == VARIANT_A64) {
		l_str(&l, "CPU: EL");
		l_dec(&l, cs->mode);
		l_str(&l, " SCTLR=");
		l_hex(&l, cs->sctlr, 8);
	} else {
		l_str(&l, "CPU: ");
		l_str(&l, a32_mode_name(cs->mode));
		l_str(&l, " CPSR=");
		l_hex(&l, cs->mode, 8);
	}
	l_emit(&l, C_WHITE);
	l_str(&l, "MIDR=");
	l_hex(&l, cs->midr, 8);
	if (variant != VARIANT_A64) {
		l_str(&l, " SCTLR=");
		l_hex(&l, cs->sctlr, 8);
	}
	l_emit(&l, C_WHITE);
	l_str(&l, "DTB=");
	l_hex(&l, dtb, 8);
	l_str(&l, " ARG=");
	l_hex(&l, arg, 8);
	l_emit(&l, C_WHITE);
	if (fi->valid) {
		l_str(&l, "DTB SIZE=");
		l_hex(&l, fi->totalsize, 8);
		l_str(&l, fi->has_bootargs ? " BOOTARGS" : " NO BOOTARGS");
	} else {
		l_str(&l, "NO VALID DTB AT THAT ADDRESS");
	}
	l_emit(&l, C_WHITE);
	g_line++;

	if (fi->has_videolfb) {
		l_str(&l, "VIDEOLFB FB=");
		l_hex(&l, fi->fb_base, 10);
		l_emit(&l, C_WHITE);
		l_str(&l, "VRAM=");
		l_hex(&l, fi->vram, 8);
		l_str(&l, " FPS=");
		l_dec(&l, fi->fps);
		l_str(&l, " FOUND=");
		l_dec(&l, fi->lcm_found);
		l_emit(&l, C_WHITE);
		l_str(&l, "LCM=");
		l_str(&l, fi->lcmname[0] ? fi->lcmname : "(NONE)");
		l_emit(&l, C_WHITE);
	} else {
		l_str(&l, "NO ATAG,VIDEOLFB IN /CHOSEN");
		l_emit(&l, C_WHITE);
	}
	if (fi->lcm_arg[0]) {
		l_str(&l, "BOOTARGS ");
		l_str(&l, fi->lcm_arg);
		l_emit(&l, C_WHITE);
	}
	if (fi->has_memory && variant != VARIANT_STUB) {
		l_str(&l, "MEMORY ");
		l_hex(&l, fi->mem_base, 9);
		l_str(&l, " +");
		l_hex(&l, fi->mem_size, 9);
		l_emit(&l, C_WHITE);
	}
	if (variant == VARIANT_STUB) {
		uint32_t k;
		for (k = 0; k < fi->n_mem; k++) {
			l_str(&l, "MEMORY ");
			l_hex(&l, fi->mem[k][0], 9);
			l_str(&l, " +");
			l_hex(&l, fi->mem[k][1], 9);
			l_emit(&l, C_WHITE);
		}
		for (k = 0; k < fi->n_rsv; k++) {
			l_str(&l, "RSV ");
			l_hex(&l, fi->rsv[k][0], 9);
			l_str(&l, " +");
			l_hex(&l, fi->rsv[k][1], 8);
			l_str(&l, " ");
			l_str(&l, fi->rsv_name[k]);
			l_emit(&l, C_WHITE);
		}
	}
	l_str(&l, "FB USED=");
	l_hex(&l, fb, 9);
	l_str(&l, " PAGES=");
	l_dec(&l, g_pages);
	l_emit(&l, C_WHITE);
	l_str(&l, "BY ");
	l_str(&l, how);
	l_str(&l, ", PITCH ");
	l_dec(&l, PITCH_PX * 4);
	l_emit(&l, C_WHITE);
#if VARIANT == 3
	{
		uint32_t frq;
		__asm__ volatile("mrc p15, 0, %0, c14, c0, 0" : "=r"(frq));
		l_str(&l, "CNTFRQ=");
		l_dec(&l, frq);
		l_emit(&l, C_WHITE);
	}
	l_str(&l, "PAYLOAD ");
	l_str(&l, PAYLOAD_NAME);
	l_str(&l, " AT ");
	l_hex(&l, A64_LOAD, 8);
	l_emit(&l, C_WHITE);
	l_str(&l, "MARKS BELOW: 0 STUB, 1 A64, 2-7 U-BOOT");
	l_emit(&l, C_WHITE);
	/* Mark 0 (white) in the row U-Boot's marks continue (mind_lk.c). */
	fill_rect(16, SCREEN_H - 100, 72, 64, C_WHITE);
#endif
	g_line++;

	/* Three bars name the pixel byte order: the maintainer reports each bar's colour. */
	l_str(&l, "BARS: 1=FFFF0000 2=FF00FF00 3=FF0000FF");
	l_emit(&l, C_WHITE);
	bar_y = TEXT_Y0 + g_line * CELL_H + 8;
	for (i = 0; i < 3; i++) {
		static const uint32_t bars[3] = {C_W1, C_W2, C_W3};
		int x = TEXT_X + i * 256;
		fill_rect(x, bar_y, 240, 80, bars[i]);
		fill_rect(x + 100, bar_y + 14, CELL_W + 12, CELL_H + 12, C_BLACK);
		{
			uint32_t keep = g_bg;
			g_bg = C_BLACK;
			draw_char(x + 106, bar_y + 20, (char)('1' + i), C_WHITE);
			g_bg = keep;
		}
	}
	g_line += 4;
}

/* The live part: the keypad's state and a counter, so a key press and a running CPU show. */
static void live_loop(void)
{
	struct line l;
	uint32_t count = 0;
	int key_line = g_line + 1;

	for (;;) {
		uint32_t i;
		g_line = key_line;
		l_reset(&l);
		l_str(&l, "KEYS KP_MEM1-5:");
		l_emit(&l, C_WHITE);
		for (i = 0; i < 5; i++) {
			l_hex(&l, rd16(KP_MEM1 + 4 * i), 4);
			l_str(&l, " ");
		}
		l_emit(&l, C_WHITE);
		l_str(&l, "ALIVE ");
		l_dec(&l, count++);
		l_emit(&l, C_WHITE);
	}
}

void probe_main(uptr dtb, uptr arg, uint32_t variant)
{
	struct fdt_info fi;
	struct cpu_state cs;
	uint64_t fb = 0;
	const char *how = "NONE";

	wdt_stop();
	read_cpu(&cs);
	fdt_scan((const uint8_t *)dtb, &fi);
	if (!choose_fb(&fi, &fb, &g_pages, &how)) {
		/* Nothing to draw on: the stub still tries its switch, the others wait. */
		g_fb = 0;
		if (variant == VARIANT_STUB)
			return;
		for (;;)
			;
	}
	g_fb = (volatile uint32_t *)(uptr)fb;
	g_bg = variant_colour(variant);
	draw_frame(variant, dtb, arg, &fi, &cs, fb, how);
	if (variant == VARIANT_STUB)
		return;
	live_loop();
}

/* The stub's SMC came back: paint the failure and its return code. */
void probe_smc_returned(uptr dtb, uptr ret)
{
	struct line l;
	g_bg = C_FAIL;
	fill_rect(0, SCREEN_H / 2, SCREEN_W, 4 * CELL_H, C_FAIL);
	g_line = (SCREEN_H / 2 - TEXT_Y0) / CELL_H + 1;
	l_reset(&l);
	l_str(&l, "SMC TO AARCH64 RETURNED R0=");
	l_hex(&l, ret, 8);
	l_emit(&l, C_WHITE);
	l_str(&l, "DTB=");
	l_hex(&l, dtb, 8);
	l_emit(&l, C_WHITE);
	live_loop();
}
