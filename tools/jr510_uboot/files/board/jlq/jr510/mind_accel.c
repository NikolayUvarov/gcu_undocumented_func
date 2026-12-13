// SPDX-License-Identifier: GPL-2.0
/*
 * MIND Core: POCO C40 accelerometer bus (DesignWare I2C5 at 0x34100000) probe and setup (100005-MOB-0046).
 * Parallel to mind_touch.c: opens I2C5's clocks and pins, verifies read-back and DW IC_COMP_TYPE (0x44570140),
 * and offers `mind_accel status` (strictly read-only) and `mind_accel probe` (reads SC7A20 0x18 reg 0x0F and
 * DA215S 0x27 reg 0x01). Once setup holds, mind_accel_fixup marks /i2c@34100000 "okay" in the OS's tree so
 * MIND's init lends only that single 4 KiB page (MC-3.1).
 */

#include <command.h>
#include <fdt_support.h>
#include <asm/io.h>
#include <linux/delay.h>
#include <linux/libfdt.h>

#define TOP_MBOX	0x34500000UL
#define MBOX_GEN_REG0	0x150
#define SSHUB_SRAM	0x3303c000UL
#define TOP_CRG		0x34511000UL
#define I2C5_CLK_REG	0x120		/* bits 2:1 mux (2 = pll_comm_12d 66.67 MHz), bit 0 gate, WE bits 18:16 */
#define CM4_SYSCTRL	0x34103000UL
#define CM4_PCLK	0x00c
#define CM4_I2C5_CLKS	(BIT(5) | BIT(6))	/* i2c5_pclk | i2c5_ic_clk */
#define PINCTRL		0x34501000UL
#define PIN_I2C5_SCL	22
#define PIN_I2C5_SDA	23
#define I2C5		0x34100000UL
#define I2C5_CLK_HZ	66666667UL

#define IC_CON		0x00
#define IC_TAR		0x04
#define IC_DATA_CMD	0x10
#define IC_FS_SCL_HCNT	0x1c
#define IC_FS_SCL_LCNT	0x20
#define IC_INTR_MASK	0x30
#define IC_RAW_INTR	0x34
#define IC_RX_TL	0x38
#define IC_TX_TL	0x3c
#define IC_CLR_INTR	0x40
#define IC_ENABLE	0x6c
#define IC_STATUS	0x70
#define IC_RXFLR	0x78
#define IC_SDA_HOLD	0x7c
#define IC_TX_ABRT_SRC	0x80
#define IC_ENABLE_STS	0x9c
#define IC_COMP_PARAM_1	0xf4
#define IC_COMP_VER	0xf8
#define IC_COMP_TYPE	0xfc
#define DW_COMP_TYPE	0x44570140U

#define IC_CON_FAST_M	0x65U		/* SLAVE_DISABLE | RESTART_EN | SPEED_FAST | MASTER_MODE */
#define IC_CMD_READ	BIT(8)
#define IC_CMD_STOP	BIT(9)
#define IC_RAW_TX_ABRT	BIT(6)
#define IC_STS_TFNF	BIT(1)
#define IC_STS_RFNE	BIT(3)

/* Non-zero once I2C5 clocks, pins and IC_COMP_TYPE verified. */
static ulong accel_hz __section(".data");

static void masked(ulong reg, u32 mask, u32 value)
{
	writel((readl(reg) & ~mask) | value, reg);
}

static int dw_enable(u32 en)
{
	int i;

	writel(en, I2C5 + IC_ENABLE);
	for (i = 0; i < 1000; i++) {
		if ((readl(I2C5 + IC_ENABLE_STS) & 1U) == (en & 1U))
			return 0;
		udelay(25);
	}
	return -1;
}

static int accel_status(void)
{
	u32 crg, cm4, scl, sda;
	int i;

	printf("MIND accel: mbox GEN_REG0..7:");
	for (i = 0; i < 8; i++)
		printf(" %08x", readl(TOP_MBOX + MBOX_GEN_REG0 + i * 4));
	printf("\nMIND accel: sshub 0x3303c000: %08x %08x %08x %08x\n",
	       readl(SSHUB_SRAM), readl(SSHUB_SRAM + 4), readl(SSHUB_SRAM + 8), readl(SSHUB_SRAM + 12));
	crg = readl(TOP_CRG + I2C5_CLK_REG);
	cm4 = readl(CM4_SYSCTRL + CM4_PCLK);
	scl = readl(PINCTRL + PIN_I2C5_SCL * 4);
	sda = readl(PINCTRL + PIN_I2C5_SDA * 4);
	printf("MIND accel: top_crg +120 %08x, cm4 +c %08x, pins SCL(%u) %08x SDA(%u) %08x\n",
	       crg, cm4, PIN_I2C5_SCL, scl, PIN_I2C5_SDA, sda);
	if ((crg & 1U) && (cm4 & CM4_I2C5_CLKS) == CM4_I2C5_CLKS) {
		printf("MIND accel: DW I2C5 COMP_TYPE %08x VER %08x PARAM %08x\n",
		       readl(I2C5 + IC_COMP_TYPE), readl(I2C5 + IC_COMP_VER), readl(I2C5 + IC_COMP_PARAM_1));
	} else {
		printf("MIND accel: I2C5 clocks gated (skipping 0x34100000 read)\n");
	}
	return 0;
}

static int accel_setup(void)
{
	u32 crg, cm4, comp;

	masked(CM4_SYSCTRL + CM4_PCLK, CM4_I2C5_CLKS, CM4_I2C5_CLKS);
	writel(0x00070005U, TOP_CRG + I2C5_CLK_REG);
	udelay(10);
	masked(PINCTRL + PIN_I2C5_SCL * 4, 0x303U, 0x100U);
	masked(PINCTRL + PIN_I2C5_SDA * 4, 0x303U, 0x100U);
	crg = readl(TOP_CRG + I2C5_CLK_REG);
	cm4 = readl(CM4_SYSCTRL + CM4_PCLK);
	if ((crg & 7U) != 5U || (cm4 & CM4_I2C5_CLKS) != CM4_I2C5_CLKS) {
		printf("MIND accel: clocks did not hold (crg %08x cm4 %08x)\n", crg, cm4);
		return -1;
	}
	comp = readl(I2C5 + IC_COMP_TYPE);
	printf("MIND accel: I2C5 COMP_TYPE %08x VER %08x\n", comp, readl(I2C5 + IC_COMP_VER));
	if (comp != DW_COMP_TYPE) {
		printf("MIND accel: unexpected COMP_TYPE (expected %08x)\n", DW_COMP_TYPE);
		return -1;
	}
	accel_hz = I2C5_CLK_HZ;
	return 0;
}

static int i2c5_read_reg(u8 addr, u8 reg, u8 *val, u32 *abrt_out)
{
	int i;

	if (dw_enable(0))
		return -1;
	writel(IC_CON_FAST_M, I2C5 + IC_CON);
	writel(43, I2C5 + IC_FS_SCL_HCNT);
	writel(111, I2C5 + IC_FS_SCL_LCNT);
	writel(21, I2C5 + IC_SDA_HOLD);
	writel(0, I2C5 + IC_RX_TL);
	writel(0, I2C5 + IC_TX_TL);
	writel(0, I2C5 + IC_INTR_MASK);
	writel(addr, I2C5 + IC_TAR);
	if (dw_enable(1))
		return -1;
	(void)readl(I2C5 + IC_CLR_INTR);
	writel(reg, I2C5 + IC_DATA_CMD);
	writel(IC_CMD_READ | IC_CMD_STOP, I2C5 + IC_DATA_CMD);
	for (i = 0; i < 2000; i++) {
		if (readl(I2C5 + IC_RAW_INTR) & IC_RAW_TX_ABRT) {
			if (abrt_out)
				*abrt_out = readl(I2C5 + IC_TX_ABRT_SRC);
			(void)readl(I2C5 + IC_CLR_INTR);
			dw_enable(0);
			return -2;
		}
		if (readl(I2C5 + IC_STATUS) & IC_STS_RFNE) {
			*val = readl(I2C5 + IC_DATA_CMD) & 0xffU;
			dw_enable(0);
			return 0;
		}
		udelay(50);
	}
	dw_enable(0);
	return -3;
}

static int accel_probe(void)
{
	u8 id = 0;
	u32 abrt = 0;
	int r;

	accel_status();
	if (!accel_hz && accel_setup())
		return -1;
	r = i2c5_read_reg(0x18, 0x0f, &id, &abrt);
	if (!r)
		printf("MIND accel: 0x18 reg 0x0f -> 0x%02x%s\n", id, id == 0x11 ? " (SC7A20)" : "");
	else
		printf("MIND accel: 0x18 reg 0x0f failed (%d, abrt %08x)\n", r, abrt);
	abrt = 0;
	r = i2c5_read_reg(0x27, 0x01, &id, &abrt);
	if (!r)
		printf("MIND accel: 0x27 reg 0x01 -> 0x%02x%s\n", id, id == 0x13 ? " (DA215S)" : "");
	else
		printf("MIND accel: 0x27 reg 0x01 failed (%d, abrt %08x)\n", r, abrt);
	return 0;
}

void mind_accel_fixup(void *blob)
{
	int node, ret;

	if (!accel_hz)
		return;
	node = fdt_path_offset(blob, "/i2c@34100000");
	ret = node < 0 ? node : fdt_setprop_u32(blob, node, "clock-frequency", accel_hz);
	node = fdt_path_offset(blob, "/i2c@34100000");
	if (!ret)
		ret = node < 0 ? node : fdt_setprop_string(blob, node, "status", "okay");
	if (ret)
		printf("MIND accel: the OS's tree lacks i2c@34100000: %d\n", ret);
	else
		printf("MIND accel: the OS's tree offers i2c5 at %lu Hz\n", accel_hz);
}

static int do_mind_accel(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	if (argc < 2)
		return accel_setup() ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
	if (!strcmp(argv[1], "status"))
		return accel_status() ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
	if (!strcmp(argv[1], "probe"))
		return accel_probe() ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
	return CMD_RET_USAGE;
}

U_BOOT_CMD(mind_accel, 2, 0, do_mind_accel, "POCO C40 accelerometer bus (DesignWare I2C5 at 0x34100000)",
	   "\n    - open I2C5 clocks and pins and check DW COMP_TYPE\n"
	   "mind_accel status\n    - read-only dump of mailbox, sshub SRAM, clocks and pins\n"
	   "mind_accel probe\n    - probe SC7A20 (0x18) and DA215S (0x27) on I2C5");
