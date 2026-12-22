// SPDX-License-Identifier: GPL-2.0
/* SSI1 for the BOE panel, from 100005-MOB-0043. No diagnostic transfers to the chip. */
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
#define SSI1		0x34102000UL
#define PLL_COMM	800000000UL
#define SSI1_DIV	9	/* 800 MHz / 10 = 80 MHz, the frost tree's ssi1 rate at its least */

#define SSI_CTRL0	0x00
#define SSI_EN		0x08
#define SSI_BAUD	0x14
#define SSI_STS		0x28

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

int mind_touch_setup(void)
{
	u32 crg, pclk, ap, v, i;

	touch_hz = 0;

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
		if ((readl(reg) & 0x303) != (pins[i].pull << 8 | pins[i].mux)) {
			printf(" %s did not read back\n", pins[i].name);
			return -1;
		}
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

#include "touch_tree.h"
#ifdef CONFIG_MIND_SD_WCN_DSI
static u32 panel_read(unsigned int reg)
{
	return readl(0x30620000UL + reg);
}

static void panel_write(unsigned int reg, u32 value)
{
	writel(value, 0x30620000UL + reg);
}

#include "panel_light.h"
#ifdef CONFIG_MIND_SD_WCN_ACCEL
bool mind_charge_panel(bool lit)
{
	const unsigned int cmds[][2] = {
		{0x10ff, 0x229}, {0x01fb, 0x229}, {0x2453, 0x229}, {0x51, 0x339},
	};
	int i;

	if (lit)
		return panel_light();
	if (panel_read(0x68) != 0x010f7f00 || !panel_wait(15, 5))
		return false;
	for (i = 0; i < 4; i++) {
		panel_write(0x70, cmds[i][0]);
		if (!panel_wait(10, 0))
			return false;
		panel_write(0x6c, cmds[i][1]);
		if (!panel_wait(15, 5))
			return false;
	}
	return true;
}
#endif
#endif

#ifdef CONFIG_MIND_SD_WCN_ACCEL
static u32 accel_read(ulong reg) { return readl(reg); }
static void accel_write(ulong reg, u32 value) { writel(value, reg); }
static void accel_delay(unsigned int us) { udelay(us); }
#include "accel_tree.h"
#endif

int mind_touch_fixup(void *blob)
{
	int ret = touch_tree(blob, touch_hz);

#ifdef CONFIG_MIND_SD_WCN_DSI
	if (!ret)
		ret = panel_tree(blob, touch_hz);
#endif
#ifdef CONFIG_MIND_SD_WCN_ACCEL
	if (!ret)
		ret = accel_tree(blob, touch_hz);
#endif
	return ret;
}
