// SPDX-License-Identifier: GPL-2.0
/*
 * MIND Core: the POCO C40's touch panel bus made ready for MIND's nvt_ts (100005-MOB-0043, for DRV's 100005-DRV-0145).
 * The Novatek NT36525B sits on ssi1 (a Synopsys SSI at 0x34102000, in the CM4 sensor hub's block) with its select on
 * GPIO 65 and its interrupt on GPIO 9 (Xiaomi's frost tree, dsi_panel_boe_nt36525b_lv.dts). As for the microSD host,
 * U-Boot opens the clocks and sets the pins, and MIND's init lends only the controller's and the GPIO block's pages:
 *  - ssi1_clk: top_crg +0x188, gate bit 0 and the divider of pll_comm (800 MHz) in bits 4:1, write enables 20:16;
 *  - ssi1_pclk: CM4 sysctrl +0xC bit 3; ssi1 as Motorola SPI: CM4 sysctrl +0x10 bit 0 (spi-jlq.c's ap_ctrl);
 *  - pins 54-56 (SSI1 TX, RX, CLK) in ssi1's function, 57 (SSI1SSN) as GPIO 65, 9 as GPIO 9; pull-up on TX and SSN.
 * `mind_touch` does that and checks it by reading back; ft_board_setup then marks ssi1 and the GPIO block "okay" in the
 * OS's tree with ssi1's input clock, so init starts nvt_ts only after a set-up that held. `mind_touch id` asks the chip
 * for its trim ID over the bus (nt36xxx.c's order), which shows the bus works before MIND runs.
 */

#include <command.h>
#include <time.h>
#include <fdt_support.h>
#include <asm/io.h>
#include <linux/delay.h>
#include <linux/libfdt.h>

#define TOP_CRG		0x34511000UL
#define SSI1_CLK	0x188
#define CM4_SYSCTRL	0x34103000UL
#define CM4_PCLK	0x00c
#define CM4_SSI1_PCLK	BIT(3)
#define CM4_AP_CTRL	0x010
#define CM4_SSI1_MOTO	BIT(0)
#define PINCTRL		0x34501000UL
#define GPIO		0x3450d000UL
#define SSI1		0x34102000UL
#define PLL_COMM	800000000UL
#define SSI1_DIV	9	/* 800 MHz / 10 = 80 MHz, the frost tree's ssi1 rate at its least */

#define SSI_CTRL0	0x00
#define SSI_CTRL1	0x04
#define SSI_EN		0x08
#define SSI_SE		0x10
#define SSI_BAUD	0x14
#define SSI_TXFTL	0x18
#define SSI_RXFTL	0x1c
#define SSI_STS		0x28
#define SSI_IE		0x2c
#define SSI_DMAC	0x4c
#define SSI_DATA	0x60
#define STS_BUSY	BIT(0)
#define STS_TFNF	BIT(1)
#define STS_RFNE	BIT(3)

#define CS_GPIO		65
#define IRQ_GPIO	9
#define SPI_HZ		10000000UL
#define SWRST_N8	0x03f0fe
#define SPI_RD_FAST	0x03f310
#define ENG_RST		0x7fff80
#define TRIM_ADDR	0x03f004

/* Pin n's register: mux bits 1:0, pull bits 9:8 (1 up) (pinctrl-jlq.h). */
static const struct { u8 pin, mux, pull; const char *name; } pins[] = {
	{ 54, 0, 1, "SSI1TX" }, { 55, 0, 0, "SSI1RX" }, { 56, 0, 0, "SSI1CLK" }, { 57, 3, 1, "SSI1SSN=GPIO65" }, { 9, 0, 0, "GPIO9" },
};

/* ssi1's input clock once `mind_touch` held, for the OS's tree; 0 until then. */
static ulong touch_hz __section(".data");

static void masked(ulong reg, u32 mask, u32 value)
{
	writel((readl(reg) & ~mask) | value, reg);
}

static int touch_setup(void)
{
	u32 crg, pclk, ap, v, i;

	printf("MIND touch: before: top_crg +188 %08x, cm4 +c %08x, +10 %08x\n", readl(TOP_CRG + SSI1_CLK),
	       readl(CM4_SYSCTRL + CM4_PCLK), readl(CM4_SYSCTRL + CM4_AP_CTRL));
	/* The pclk first: then the controller's registers can be read. */
	masked(CM4_SYSCTRL + CM4_PCLK, CM4_SSI1_PCLK, CM4_SSI1_PCLK);
	writel(0x001f0000 | SSI1_DIV << 1 | 1, TOP_CRG + SSI1_CLK);
	udelay(10);
	masked(CM4_SYSCTRL + CM4_AP_CTRL, CM4_SSI1_MOTO, CM4_SSI1_MOTO);
	printf("MIND touch: pins");
	for (i = 0; i < ARRAY_SIZE(pins); i++) {
		ulong reg = PINCTRL + pins[i].pin * 4;

		v = readl(reg);
		masked(reg, 0x303, pins[i].pull << 8 | pins[i].mux);
		printf(" %s %x>%x", pins[i].name, v, readl(reg));
	}
	printf("\n");
	crg = readl(TOP_CRG + SSI1_CLK);
	pclk = readl(CM4_SYSCTRL + CM4_PCLK);
	ap = readl(CM4_SYSCTRL + CM4_AP_CTRL);
	printf("MIND touch: after: top_crg +188 %08x, cm4 +c %08x, +10 %08x\n", crg, pclk, ap);
	if (!(crg & 1) || ((crg >> 1) & 0xf) != SSI1_DIV || !(pclk & CM4_SSI1_PCLK) || !(ap & CM4_SSI1_MOTO)) {
		printf("MIND touch: the clocks did not read back as written: nvt_ts stays off\n");
		return -1;
	}
	/* The controller answers when its BAUD register keeps what is written (it reads zero while unclocked). */
	writel(0, SSI1 + SSI_EN);
	writel(8, SSI1 + SSI_BAUD);
	v = readl(SSI1 + SSI_BAUD);
	printf("MIND touch: ssi1 BAUD reads %x after 8 is written; CTRL0 %08x, STS %08x\n", v, readl(SSI1 + SSI_CTRL0),
	       readl(SSI1 + SSI_STS));
	if ((v & 0xffff) != 8) {
		printf("MIND touch: ssi1 does not answer: nvt_ts stays off\n");
		return -1;
	}
	touch_hz = PLL_COMM / (SSI1_DIV + 1);
	printf("MIND touch: ssi1 at %lu Hz in; nvt_ts may start\n", touch_hz);
	return 0;
}

static void cs(int active)
{
	u32 bit = BIT(CS_GPIO % 16);

	writel(bit << 16 | (active ? 0 : bit), GPIO + (CS_GPIO / 16) * 4);
}

static int wait_sts(u32 bit, int set)
{
	int i;

	for (i = 0; i < 200000; i++)
		if (!!(readl(SSI1 + SSI_STS) & bit) == set)
			return 0;
	return -1;
}

static int xfer(const u8 *tx, u8 *rx, int len)
{
	int i, ret = 0;

	cs(1);
	writel(1, SSI1 + SSI_EN);
	for (i = 0; i < len && !ret; i++) {
		if (wait_sts(STS_TFNF, 1)) { ret = -1; break; }
		writel(tx[i], SSI1 + SSI_DATA);
		if (wait_sts(STS_RFNE, 1)) { ret = -1; break; }
		if (rx)
			rx[i] = readl(SSI1 + SSI_DATA);
		else
			readl(SSI1 + SSI_DATA);
	}
	if (!ret && wait_sts(STS_BUSY, 0))
		ret = -1;
	writel(0, SSI1 + SSI_EN);
	cs(0);
	if (ret)
		printf("MIND touch: a transfer stalled at byte %d (STS %08x)\n", i, readl(SSI1 + SSI_STS));
	return ret;
}

static int nvt_write(u32 addr, u8 value)
{
	u8 page[3] = { 0xff, addr >> 15, addr >> 7 }, w[2] = { 0x80 | (addr & 0x7f), value };

	return xfer(page, NULL, 3) || xfer(w, NULL, 2);
}

static int nvt_read(u32 addr, u8 *out, int len)
{
	u8 page[3] = { 0xff, addr >> 15, addr >> 7 }, tx[16] = { addr & 0x7f }, rx[16];

	if (len > 14 || xfer(page, NULL, 3) || xfer(tx, rx, len + 2))
		return -1;
	memcpy(out, rx + 2, len);
	return 0;
}

static int touch_id(void)
{
	u32 div = DIV_ROUND_UP(touch_hz / SPI_HZ, 2) * 2, bit = BIT(CS_GPIO % 16);
	u8 id[6];
	int try;

	if (!touch_hz && touch_setup())
		return -1;
	writel(0, SSI1 + SSI_IE);
	writel(0, SSI1 + SSI_EN);
	writel(7, SSI1 + SSI_CTRL0);
	writel(0, SSI1 + SSI_CTRL1);
	writel(0, SSI1 + SSI_TXFTL);
	writel(0, SSI1 + SSI_RXFTL);
	writel(0, SSI1 + SSI_DMAC);
	writel(div, SSI1 + SSI_BAUD);
	writel(1, SSI1 + SSI_SE);
	cs(0);
	writel(bit << 16 | bit, GPIO + 0x40 + (CS_GPIO / 16) * 4);
	printf("MIND touch: SPI at %lu Hz (divider %u), CTRL0 %08x; select GPIO%u out %u dir %u; interrupt GPIO%u reads %u\n",
	       touch_hz / div, div, readl(SSI1 + SSI_CTRL0), CS_GPIO,
	       !!(readl(GPIO + (CS_GPIO / 16) * 4) & bit), !!(readl(GPIO + 0x40 + (CS_GPIO / 16) * 4) & bit), IRQ_GPIO,
	       !!(readl(GPIO + 0x80 + (IRQ_GPIO / 32) * 4) & BIT(IRQ_GPIO % 32)));
	if (nvt_write(ENG_RST, 0x5a))
		return -1;
	mdelay(10);
	for (try = 0; try < 5; try++) {
		if (nvt_write(SWRST_N8, 0x69))
			return -1;
		mdelay(5);
		if (nvt_write(SPI_RD_FAST, 0) || nvt_read(TRIM_ADDR, id, 6))
			return -1;
		printf("MIND touch: trim ID %02x %02x %02x %02x %02x %02x%s\n", id[0], id[1], id[2], id[3], id[4], id[5],
		       id[3] == 0x25 && id[4] == 0x65 && id[5] == 0x03 ? ": a Novatek NT36525 family chip" : "");
		if (id[4] == 0x65 || id[4] == 0x66 || id[4] == 0x67) {
			/* The bus's real rate: 100 reads of 14 bytes (1900 bytes with their pages and commands) timed. */
			ulong start = timer_get_us(), us;

			for (try = 0; try < 100; try++)
				if (nvt_read(TRIM_ADDR, id, 14))
					return -1;
			us = timer_get_us() - start;
			printf("MIND touch: 100 reads of 14 bytes (1900 bytes with pages and commands) in %lu us: about %lu kHz\n",
			       us, us ? 1900UL * 8 * 1000 / us : 0);
			return 0;
		}
		mdelay(10);
	}
	printf("MIND touch: no Novatek trim ID in 5 tries\n");
	return -1;
}

/* Called by ft_board_setup: ssi1 and the GPIO block "okay", with ssi1's input clock, after a set-up that held. */
void mind_touch_fixup(void *blob)
{
	int node, ret;

	if (!touch_hz)
		return;
	/* Each offset looked up after the write before it: a property that changes size moves the nodes after it. */
	node = fdt_path_offset(blob, "/gpio@3450d000");
	ret = node < 0 ? node : fdt_setprop_string(blob, node, "status", "okay");
	node = fdt_path_offset(blob, "/spi@34102000");
	if (!ret)
		ret = node < 0 ? node : fdt_setprop_u32(blob, node, "clock-frequency", touch_hz);
	node = fdt_path_offset(blob, "/spi@34102000");
	if (!ret)
		ret = node < 0 ? node : fdt_setprop_string(blob, node, "status", "okay");
	if (ret)
		printf("MIND touch: the OS's tree lacks ssi1 or the GPIO block: %d\n", ret);
	else
		printf("MIND touch: the OS's tree offers ssi1 at %lu Hz and the GPIO block\n", touch_hz);
}

static int do_mind_touch(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	if (argc < 2)
		return touch_setup() ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
	if (!strcmp(argv[1], "id"))
		return touch_id() ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
	return CMD_RET_USAGE;
}

U_BOOT_CMD(mind_touch, 2, 0, do_mind_touch, "the touch panel's bus for MIND's nvt_ts (ssi1's clocks and pins)",
	   "\n    - open ssi1's clocks, set its pins, check them; the OS's tree then offers ssi1 to nvt_ts\n"
	   "mind_touch id\n    - ask the Novatek chip for its trim ID over ssi1");
