/* JR510 first-light probe: finds the scanout the bootloader leaves on the Mali-D32 and draws a report on it. */
#include <stdint.h>
#include "font.h"

typedef uintptr_t uptr;

/* The display controller (jlq_jr510.dts display@30600000, arm,mali-d32); build.py may point these at RAM for QEMU. */
#ifndef D32_BASE
#define D32_BASE 0x30600000ul
#endif
/* The AP watchdog, a DesignWare APB WDT (wdt0 in jr510's tree, drivers/soc/jlq/sysdump/jlq_wdt.c). */
#ifndef WDT_BASE
#define WDT_BASE 0x30707000ul
#endif
/* logo_mem_region in jlq_jr510.dts, used when the tree LK passes does not name it. */
#define LOGO_MEM_DEFAULT 0xA0000000ul

/* D71-family register layout (drivers/soc/jlq/display/komeda/d71/d71_regs.h). */
#define D71_BLOCK_SIZE 0x200
#define GLB_ARCH_ID 0x000
#define GLB_CORE_ID 0x004
#define GLB_CORE_INFO 0x008
#define BLK_BLOCK_INFO 0x000
#define BLK_CONTROL 0x0D0
#define LAYER_FMT 0x0D8
#define BLK_IN_SIZE 0x0E0
#define BLK_P0_PTR_LOW 0x100
#define BLK_P0_PTR_HIGH 0x104
#define BLK_P0_STRIDE 0x108
#define AD_CONTROL 0x160
#define BS_ACTIVESIZE 0x0E0
#define BLK_TYPE_LAYER 0x10
#define BLK_TYPE_DOU_BS 0x31
#define L_EN (1u << 0)
#define L_TBU_EN (1u << 16)
#define AD_AEN (1u << 0)

/* DesignWare WDT registers. */
#define WDOG_CONTROL 0x00
#define WDOG_TORR 0x04
#define WDOG_CCVR 0x08
#define WDOG_CRR 0x0C
#define WDOG_KICK 0x76

/* RGB colours; enc() turns them into the layer's pixel format. */
#define C_WHITE 0xFFFFFFu
#define C_BLACK 0x000000u
#define C_RED 0xFF0000u
#define C_GREEN 0x00FF00u
#define C_BLUE 0x0000FFu
#define C_OK 0x008000u      /* green: the scanout read from the display controller */
#define C_LOGO 0x900090u    /* magenta: logo_mem_region from the tree */
#define C_GUESS 0x505050u   /* grey: the default address, nothing confirmed it */

#define MAX_LAYERS 8
#define MAX_RSV 24
#define MAX_MEM 4

struct layer {
	uint32_t off, info, ctrl, fmt, in_size, stride, ad;
	uint64_t p0;
};

struct d32_info {
	uint32_t arch, core, core_info, n_blocks, n_layers, bs_off, bs_active;
	struct layer l[MAX_LAYERS];
};

struct fdt_info {
	int valid;
	uint32_t totalsize;
	char model[64];
	uint32_t n_mem;
	uint64_t mem[MAX_MEM][2];
	uint32_t n_rsv;
	uint64_t rsv[MAX_RSV][2];
	char rsv_name[MAX_RSV][24];
	uint64_t logo_base, logo_size;
	const char *bootargs;
	uint32_t bootargs_len;
	uint32_t board_id, panel_id;
	int has_board_id, has_panel_id;
};

/* Where the picture goes. */
struct fb {
	uptr base;
	uint32_t w, h, stride, fmt, bpp;
};

void *memset(void *d, int c, unsigned long n);
void *memcpy(void *d, const void *s, unsigned long n);
void probe_main(uptr x0, uptr x1, uptr x2, uptr x3, uptr pc);

static struct fb g_fb;
static uint32_t g_bg;
static int g_y;
static int g_scale = 3;
static int g_cached;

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

/* Byte-wise loads: with the MMU off all memory is device memory, where unaligned access faults. */
static uint32_t be32(const uint8_t *p)
{
	return ((uint32_t)p[0] << 24) | ((uint32_t)p[1] << 16) | ((uint32_t)p[2] << 8) | p[3];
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

/* A plausible DTB address: in DRAM-like space and 8-byte aligned. */
static int dtb_addr_ok(uptr a)
{
	return a >= 0x40000000ul && a < 0x200000000ul && !(a & 7);
}

/* Walks the tree for the model, /memory, /reserved-memory's children, /chosen/bootargs and JLQ's board ids. */
static void fdt_scan(uptr dtb, struct fdt_info *fi)
{
	const uint8_t *fdt = (const uint8_t *)dtb;
	uint32_t off_struct, off_strings, size_struct, version;
	const uint8_t *p, *end;
	int depth = 0, in_chosen = 0, in_memory = 0, in_rsv = 0;
	const char *node_name = "";
	uint32_t addr_cells = 2, size_cells = 2, rsv_ac = 2, rsv_sc = 2;

	memset(fi, 0, sizeof(*fi));
	if (!dtb_addr_ok(dtb) || be32(fdt) != 0xD00DFEEDu)
		return;
	fi->totalsize = be32(fdt + 4);
	off_struct = be32(fdt + 8);
	off_strings = be32(fdt + 12);
	version = be32(fdt + 20);
	size_struct = version >= 17 ? be32(fdt + 36) : fi->totalsize - off_struct;
	if (fi->totalsize > 0x400000 || off_struct >= fi->totalsize || off_strings >= fi->totalsize)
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
			else if (depth == 1 && str_eq(pname, "model"))
				str_copy(fi->model, (const char *)val, sizeof(fi->model), 0);
			else if (depth == 1 && len >= 4 && str_eq(pname, "jlq,board-id")) {
				fi->board_id = be32(val);
				fi->has_board_id = 1;
			} else if (depth == 1 && len >= 4 && str_eq(pname, "jlq,panel-id")) {
				fi->panel_id = be32(val);
				fi->has_panel_id = 1;
			} else if (depth == 2 && in_rsv && len == 4 && str_eq(pname, "#address-cells"))
				rsv_ac = be32(val);
			else if (depth == 2 && in_rsv && len == 4 && str_eq(pname, "#size-cells"))
				rsv_sc = be32(val);
			else if (depth == 2 && in_chosen && str_eq(pname, "bootargs")) {
				fi->bootargs = (const char *)val;
				fi->bootargs_len = len;
			} else if (depth == 2 && in_memory && str_eq(pname, "reg")) {
				uint32_t stride = 4 * (addr_cells + size_cells), k;
				if (addr_cells >= 1 && addr_cells <= 2 && size_cells >= 1 && size_cells <= 2) {
					for (k = 0; k < len / stride && fi->n_mem < MAX_MEM; k++, fi->n_mem++) {
						fi->mem[fi->n_mem][0] = read_cells(val + k * stride, addr_cells);
						fi->mem[fi->n_mem][1] = read_cells(val + k * stride + 4 * addr_cells, size_cells);
					}
				}
			} else if (depth == 3 && in_rsv && str_eq(pname, "reg") && fi->n_rsv < MAX_RSV) {
				uint32_t stride = 4 * (rsv_ac + rsv_sc);
				if (rsv_ac >= 1 && rsv_ac <= 2 && rsv_sc >= 1 && rsv_sc <= 2 && len >= stride) {
					uint64_t b = read_cells(val, rsv_ac), s = read_cells(val + 4 * rsv_ac, rsv_sc);
					fi->rsv[fi->n_rsv][0] = b;
					fi->rsv[fi->n_rsv][1] = s;
					str_copy(fi->rsv_name[fi->n_rsv], node_name, sizeof(fi->rsv_name[0]), '@');
					if (str_starts(node_name, "logo_mem")) {
						fi->logo_base = b;
						fi->logo_size = s;
					}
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

/* Reads the D32's blocks: every layer's control, format, size and plane 0, and the output's active size. */
static void d32_scan(struct d32_info *di)
{
	uint32_t i;
	memset(di, 0, sizeof(*di));
	di->arch = rd32(D32_BASE + GLB_ARCH_ID);
	di->core = rd32(D32_BASE + GLB_CORE_ID);
	di->core_info = rd32(D32_BASE + GLB_CORE_INFO);
	di->n_blocks = di->core_info & 0xFF;
	if (di->n_blocks > 0x7F)
		di->n_blocks = 0x7F;
	for (i = 1; i < di->n_blocks; i++) {
		uptr b = D32_BASE + i * D71_BLOCK_SIZE;
		uint32_t info = rd32(b + BLK_BLOCK_INFO);
		uint32_t type = (info >> 8) & 0xFF;
		if (type == BLK_TYPE_LAYER && di->n_layers < MAX_LAYERS) {
			struct layer *l = &di->l[di->n_layers++];
			l->off = i * D71_BLOCK_SIZE;
			l->info = info;
			l->ctrl = rd32(b + BLK_CONTROL);
			l->fmt = rd32(b + LAYER_FMT);
			l->in_size = rd32(b + BLK_IN_SIZE);
			l->p0 = rd32(b + BLK_P0_PTR_LOW) | ((uint64_t)rd32(b + BLK_P0_PTR_HIGH) << 32);
			l->stride = rd32(b + BLK_P0_STRIDE);
			l->ad = rd32(b + AD_CONTROL);
		} else if (type == BLK_TYPE_DOU_BS && !di->bs_off) {
			di->bs_off = i * D71_BLOCK_SIZE;
			di->bs_active = rd32(b + BS_ACTIVESIZE);
		}
	}
}

/* Bytes per pixel of a komeda hardware format id (d71_dev.c's table); 0 if the probe cannot draw it. */
static uint32_t fmt_bpp(uint32_t fmt)
{
	fmt &= 0x3F;
	if (fmt >= 0x08 && fmt <= 0x0B)
		return 4;
	if (fmt >= 0x10 && fmt <= 0x13)
		return 4;
	if (fmt == 0x18 || fmt == 0x19)
		return 3;
	if (fmt == 0x22 || fmt == 0x23)
		return 2;
	return 0;
}

/* An RGB colour in the layer's format, as the value stored at the pixel (little-endian). */
static uint32_t enc(uint32_t rgb)
{
	uint32_t r = (rgb >> 16) & 0xFF, g = (rgb >> 8) & 0xFF, b = rgb & 0xFF;
	switch (g_fb.fmt & 0x3F) {
	case 0x09: case 0x11: return 0xFF000000u | (b << 16) | (g << 8) | r;
	case 0x0A: case 0x12: return (r << 24) | (g << 16) | (b << 8) | 0xFF;
	case 0x0B: case 0x13: return (b << 24) | (g << 16) | (r << 8) | 0xFF;
	case 0x18: return (r << 16) | (g << 8) | b;
	case 0x19: return (b << 16) | (g << 8) | r;
	case 0x22: return ((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3);
	case 0x23: return ((b >> 3) << 11) | ((g >> 2) << 5) | (r >> 3);
	default: return 0xFF000000u | (r << 16) | (g << 8) | b;
	}
}

/* Cleans the rows just drawn to memory when the bootloader left the D-cache on. */
static void clean_rows(int y, int h)
{
	uptr a, e;
	if (!g_cached)
		return;
	a = (g_fb.base + (uptr)y * g_fb.stride) & ~63ul;
	e = g_fb.base + (uptr)(y + h) * g_fb.stride;
	for (; a < e; a += 64)
		__asm__ volatile("dc cvac, %0" : : "r"(a) : "memory");
	__asm__ volatile("dsb sy" : : : "memory");
}

static void fill_rect(int x, int y, int w, int h, uint32_t rgb)
{
	uint32_t v = enc(rgb);
	int i, j;
	if (!g_fb.base || x < 0 || y < 0)
		return;
	if (x + w > (int)g_fb.w)
		w = (int)g_fb.w - x;
	if (y + h > (int)g_fb.h)
		h = (int)g_fb.h - y;
	if (w <= 0 || h <= 0)
		return;
	for (j = y; j < y + h; j++) {
		uptr row = g_fb.base + (uptr)j * g_fb.stride + (uptr)x * g_fb.bpp;
		if (g_fb.bpp == 4) {
			volatile uint32_t *p = (volatile uint32_t *)row;
			for (i = 0; i < w; i++)
				p[i] = v;
		} else if (g_fb.bpp == 2) {
			volatile uint16_t *p = (volatile uint16_t *)row;
			for (i = 0; i < w; i++)
				p[i] = (uint16_t)v;
		} else {
			volatile uint8_t *p = (volatile uint8_t *)row;
			for (i = 0; i < w; i++) {
				p[3 * i] = (uint8_t)v;
				p[3 * i + 1] = (uint8_t)(v >> 8);
				p[3 * i + 2] = (uint8_t)(v >> 16);
			}
		}
	}
	clean_rows(y, h);
}

static int cell_w(void) { return 6 * g_scale; }
static int cell_h(void) { return 9 * g_scale; }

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
	fill_rect(x, y, cell_w(), cell_h(), g_bg);
	for (r = 0; r < 7; r++) {
		for (c = 0; c < 5; c++) {
			if (font_rows[idx][r] & (0x10 >> c))
				fill_rect(x + g_scale + c * g_scale, y + g_scale + r * g_scale, g_scale, g_scale, fg);
		}
	}
}

/* Text runs from the left edge and wraps at the right one. */
#define TEXT_X 0
#define TEXT_Y0 96

static void draw_line_wrapped(const char *s, uint32_t n, uint32_t fg)
{
	uint32_t cols = (g_fb.w - TEXT_X) / (uint32_t)cell_w(), i = 0;
	while (i < n && g_y + cell_h() <= (int)g_fb.h) {
		uint32_t c;
		for (c = 0; c < cols && i < n; c++, i++)
			draw_char(TEXT_X + (int)c * cell_w(), g_y, s[i], fg);
		g_y += cell_h();
	}
	if (!n)
		g_y += cell_h();
}

/* A small string builder for the lines on screen. */
struct line {
	char buf[160];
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

static void l_dec(struct line *l, uint64_t v)
{
	char tmp[24];
	int n = 0;
	do {
		tmp[n++] = (char)('0' + v % 10);
		v /= 10;
	} while (v && n < 24);
	while (n-- > 0) {
		if (l->n + 1 < sizeof(l->buf))
			l->buf[l->n++] = tmp[n];
	}
	l->buf[l->n] = 0;
}

static void l_emit(struct line *l, uint32_t fg)
{
	draw_line_wrapped(l->buf, l->n, fg);
	l_reset(l);
}

struct cpu_state {
	uint32_t el;
	uint64_t sctlr, midr, cntfrq, mpidr;
};

static void read_cpu(struct cpu_state *cs)
{
	uint64_t el;
	__asm__ volatile("mrs %0, CurrentEL" : "=r"(el));
	cs->el = (uint32_t)((el >> 2) & 3);
	__asm__ volatile("mrs %0, midr_el1" : "=r"(cs->midr));
	__asm__ volatile("mrs %0, mpidr_el1" : "=r"(cs->mpidr));
	__asm__ volatile("mrs %0, cntfrq_el0" : "=r"(cs->cntfrq));
	if (cs->el == 3)
		__asm__ volatile("mrs %0, sctlr_el3" : "=r"(cs->sctlr));
	else if (cs->el == 2)
		__asm__ volatile("mrs %0, sctlr_el2" : "=r"(cs->sctlr));
	else
		__asm__ volatile("mrs %0, sctlr_el1" : "=r"(cs->sctlr));
}

static uint64_t cntpct(void)
{
	uint64_t v;
	__asm__ volatile("isb; mrs %0, cntpct_el0" : "=r"(v));
	return v;
}

/* How the framebuffer was found; the background colour says it. */
enum fb_source { FB_NONE, FB_LAYER, FB_LOGO, FB_GUESS };

/* A layer the probe can draw on: enabled, linear, not behind the SMMU, plane 0 in DRAM. */
static int layer_usable(const struct layer *l)
{
	uint32_t w = l->in_size & 0x1FFF, h = (l->in_size >> 16) & 0x1FFF, bpp = fmt_bpp(l->fmt);
	return (l->ctrl & L_EN) && !(l->ctrl & L_TBU_EN) && !(l->ad & AD_AEN) && bpp && w >= 64 && h >= 64 &&
	       l->stride >= w * bpp && l->p0 >= 0x40000000ull && l->p0 < 0x200000000ull;
}

static enum fb_source choose_fb(const struct d32_info *di, const struct fdt_info *fi, int *which)
{
	uint32_t i, best_area = 0;
	*which = -1;
	for (i = 0; i < di->n_layers; i++) {
		const struct layer *l = &di->l[i];
		uint32_t area = (l->in_size & 0x1FFF) * ((l->in_size >> 16) & 0x1FFF);
		if (layer_usable(l) && area > best_area) {
			best_area = area;
			*which = (int)i;
		}
	}
	if (*which >= 0) {
		const struct layer *l = &di->l[*which];
		g_fb.base = (uptr)l->p0;
		g_fb.w = l->in_size & 0x1FFF;
		g_fb.h = (l->in_size >> 16) & 0x1FFF;
		g_fb.stride = l->stride;
		g_fb.fmt = l->fmt & 0x3F;
		g_fb.bpp = fmt_bpp(l->fmt);
		return FB_LAYER;
	}
	/* Fallback: the panel's size (720x1650) in ARGB8888 at the logo region's start. */
	g_fb.w = 720;
	g_fb.h = 1650;
	g_fb.stride = 720 * 4;
	g_fb.fmt = 0x08;
	g_fb.bpp = 4;
	if (fi->logo_base && fi->logo_size >= (uint64_t)g_fb.stride * g_fb.h) {
		g_fb.base = (uptr)fi->logo_base;
		return FB_LOGO;
	}
	g_fb.base = LOGO_MEM_DEFAULT;
	return FB_GUESS;
}

static void l_reg(struct line *l, const char *name, uint64_t v, int digits)
{
	l_str(l, name);
	l_hex(l, v, digits);
}

static void draw_report(const struct cpu_state *cs, uptr x0, uptr x1, uptr x2, uptr x3, uptr pc,
			const struct fdt_info *fi, const struct d32_info *di, enum fb_source src, int which)
{
	struct line l;
	uint32_t i, colour = src == FB_LAYER ? C_OK : src == FB_LOGO ? C_LOGO : C_GUESS;

	g_bg = colour;
	fill_rect(0, 0, (int)g_fb.w, (int)g_fb.h, g_bg);
	/* Markers inset from the rounded corners: top-left, top-right, bottom-left small, bottom-right big. */
	fill_rect(40, 40, 32, 32, C_WHITE);
	fill_rect((int)g_fb.w - 72, 40, 32, 32, C_WHITE);
	fill_rect(40, (int)g_fb.h - 72, 32, 32, C_WHITE);
	fill_rect((int)g_fb.w - 104, (int)g_fb.h - 104, 64, 64, C_WHITE);

	g_y = TEXT_Y0;
	g_scale = 3;
	l_reset(&l);
	l_str(&l, "MIND CORE JR510 PROBE 100005-MOB-0027");
	l_emit(&l, C_WHITE);
	l_str(&l, src == FB_LAYER ? "FB FROM D32 LAYER (GREEN)" :
		  src == FB_LOGO ? "FB = LOGO_MEM IN DTB (MAGENTA)" : "FB GUESSED A0000000 (GREY)");
	l_emit(&l, C_WHITE);
	l_reg(&l, "EL", cs->el, 1);
	l_reg(&l, " SCTLR=", cs->sctlr, 8);
	l_reg(&l, " MIDR=", cs->midr, 8);
	l_emit(&l, C_WHITE);
	l_reg(&l, "PC=", pc, 9);
	l_str(&l, " CNTFRQ=");
	l_dec(&l, cs->cntfrq);
	l_emit(&l, C_WHITE);
	l_reg(&l, "X0=", x0, 9);
	l_reg(&l, " X1=", x1, 9);
	l_emit(&l, C_WHITE);
	l_reg(&l, "X2=", x2, 9);
	l_reg(&l, " X3=", x3, 9);
	l_emit(&l, C_WHITE);
	l_reg(&l, "MPIDR=", cs->mpidr, 8);
	l_emit(&l, C_WHITE);

	if (fi->valid) {
		l_reg(&l, "DTB SIZE=", fi->totalsize, 6);
		if (fi->has_board_id)
			l_reg(&l, " BOARD=", fi->board_id, 2);
		if (fi->has_panel_id)
			l_reg(&l, " PANEL=", fi->panel_id, 2);
		l_emit(&l, C_WHITE);
		if (fi->model[0]) {
			l_str(&l, fi->model);
			l_emit(&l, C_WHITE);
		}
		for (i = 0; i < fi->n_mem; i++) {
			l_reg(&l, "MEM ", fi->mem[i][0], 9);
			l_reg(&l, " +", fi->mem[i][1], 9);
			l_emit(&l, C_WHITE);
		}
	} else {
		l_str(&l, "X0 IS NOT A DTB");
		l_emit(&l, C_WHITE);
	}

	l_reg(&l, "D32 ARCH=", di->arch, 8);
	l_reg(&l, " CORE=", di->core, 8);
	l_emit(&l, C_WHITE);
	l_reg(&l, "INFO=", di->core_info, 8);
	l_reg(&l, " BS ", di->bs_off, 4);
	l_reg(&l, "=", di->bs_active, 8);
	l_emit(&l, C_WHITE);
	g_scale = 2;
	for (i = 0; i < di->n_layers; i++) {
		const struct layer *ly = &di->l[i];
		l_str(&l, (int)i == which ? "*L" : " L");
		l_hex(&l, ly->off, 4);
		l_reg(&l, " C=", ly->ctrl, 8);
		l_reg(&l, " F=", ly->fmt, 2);
		l_reg(&l, " AD=", ly->ad, 2);
		l_reg(&l, " I=", ly->in_size, 8);
		l_reg(&l, " P0=", ly->p0, 9);
		l_reg(&l, " S=", ly->stride, 4);
		l_emit(&l, C_WHITE);
	}
	g_scale = 3;
	l_reg(&l, "FB=", g_fb.base, 9);
	l_str(&l, " ");
	l_dec(&l, g_fb.w);
	l_str(&l, "X");
	l_dec(&l, g_fb.h);
	l_str(&l, " S=");
	l_dec(&l, g_fb.stride);
	l_reg(&l, " F=", g_fb.fmt, 2);
	l_emit(&l, C_WHITE);

	/* Bars drawn in the layer's own format: red, green, blue if the format is read right. */
	{
		int y = g_y + 6, k;
		static const uint32_t bars[3] = {C_RED, C_GREEN, C_BLUE};
		for (k = 0; k < 3; k++) {
			int x = 24 + k * 232;
			fill_rect(x, y, 208, 64, bars[k]);
			fill_rect(x + 86, y + 10, cell_w() + 12, cell_h() + 12, C_BLACK);
			{
				uint32_t keep = g_bg;
				g_bg = C_BLACK;
				draw_char(x + 92, y + 16, (char)('1' + k), C_WHITE);
				g_bg = keep;
			}
		}
		g_y = y + 64 + 8;
	}
	l_str(&l, "BARS 1 RED 2 GREEN 3 BLUE");
	l_emit(&l, C_WHITE);
}

/* The reserved regions and the command line, in the small font, below the live lines. */
static void draw_tree_lists(const struct fdt_info *fi)
{
	struct line l;
	uint32_t i;
	g_scale = 2;
	l_reset(&l);
	for (i = 0; i < fi->n_rsv; i++) {
		l_str(&l, fi->rsv_name[i]);
		l_reg(&l, " ", fi->rsv[i][0], 9);
		l_reg(&l, " +", fi->rsv[i][1], 8);
		l_emit(&l, C_WHITE);
	}
	if (fi->bootargs) {
		uint32_t n = fi->bootargs_len;
		while (n && !fi->bootargs[n - 1])
			n--;
		l_str(&l, "BOOTARGS:");
		l_emit(&l, C_WHITE);
		draw_line_wrapped(fi->bootargs, n, C_WHITE);
	} else if (fi->valid) {
		l_str(&l, "NO BOOTARGS IN /CHOSEN");
		l_emit(&l, C_WHITE);
	}
}

/* Reads the watchdog, kicks it and tries to turn it off (jlq_wdt_disable clears WDT_EN). */
static void wdt_quiet(uint32_t out[4])
{
	out[0] = rd32(WDT_BASE + WDOG_CONTROL);
	out[1] = rd32(WDT_BASE + WDOG_TORR);
	wr32(WDT_BASE + WDOG_CRR, WDOG_KICK);
	wr32(WDT_BASE + WDOG_CONTROL, out[0] & ~1u);
	out[2] = rd32(WDT_BASE + WDOG_CONTROL);
	out[3] = rd32(WDT_BASE + WDOG_CCVR);
}

void probe_main(uptr x0, uptr x1, uptr x2, uptr x3, uptr pc)
{
	static struct fdt_info fi;
	static struct d32_info di;
	struct cpu_state cs;
	struct line l;
	uint32_t wdt[4];
	enum fb_source src;
	int which, live_y;
	uint64_t t0, count = 0;

	read_cpu(&cs);
	g_cached = (cs.sctlr & 5) == 5;
	t0 = cntpct();
	fdt_scan(x0, &fi);
	/* Stage 0: a dark frame in the logo region, so a hang reading the D32 still shows on screen if that is the scanout. */
	choose_fb(&di, &fi, &which);
	g_bg = 0x202020u;
	fill_rect(0, 0, (int)g_fb.w, (int)g_fb.h, g_bg);
	g_y = TEXT_Y0;
	l_reset(&l);
	l_str(&l, "JR510 PROBE: READING THE D32...");
	l_emit(&l, C_WHITE);
	d32_scan(&di);
	src = choose_fb(&di, &fi, &which);
	draw_report(&cs, x0, x1, x2, x3, pc, &fi, &di, src, which);

	/* The watchdog comes after the first picture, so a fault there still leaves it on screen. */
	l_reset(&l);
	wdt_quiet(wdt);
	l_reg(&l, "WDT C=", wdt[0], 8);
	l_reg(&l, " T=", wdt[1], 8);
	l_reg(&l, " AFTER=", wdt[2], 2);
	l_emit(&l, C_WHITE);
	live_y = g_y;
	g_y = live_y + cell_h();
	draw_tree_lists(&fi);

	for (;;) {
		uint64_t secs = cs.cntfrq ? (cntpct() - t0) / cs.cntfrq : 0;
		wr32(WDT_BASE + WDOG_CRR, WDOG_KICK);
		g_scale = 3;
		g_y = live_y;
		l_str(&l, "ALIVE ");
		l_dec(&l, count++);
		l_str(&l, " T=");
		l_dec(&l, secs);
		l_str(&l, "S");
		l_emit(&l, C_WHITE);
	}
}
