// SPDX-License-Identifier: GPL-2.0+
/*
 * The microSD host of the JLQ JR510 (POCO C40), a Synopsys DWC MSHC (100005-MOB-0027).
 * What differs from a plain SDHCI, as the stock kernel's sdhci-jlq driver does it (Xiaomi's
 * frost-r-oss tree; only register offsets and the sequence are taken, no code):
 *  - the card clock comes from top_crg's divider of pll_comm (800 MHz), not the SDHCI divider;
 *  - the host's bus, base and card clocks are gated in the hblk sysctrl, its reset too;
 *  - the card supply is PM6125 L22 and the I/O supply L5 (slave 1), set over SPMI;
 *  - the PHY's clock delay line is set for each clock, the sample delay line bypassed.
 * Transfers are PIO. The eMMC host (0x34458000) is refused: this build never drives it.
 */

#include <dm.h>
#include <log.h>
#include <malloc.h>
#include <mmc.h>
#include <sdhci.h>
#include <asm/io.h>
#include <linux/bitfield.h>
#include <linux/delay.h>
#include <linux/kernel.h>
#include <power/pmic.h>

/* The eMMC host: never driven by this build. */
#define JLQ_EMMC_HOST		0x34458000UL

/* pll_comm, the parent of every card clock divider (the stock tree). */
#define JLQ_PLL_COMM		800000000UL
/* The card clock divider in top_crg: value in bits 12:1, write enables in bits 28:17; gate bit 0, its write enable bit 16. */
#define CRG_DIV_SHIFT		1
#define CRG_DIV_MASK		0xfff
#define CRG_DIV_WE_SHIFT	17
#define CRG_DIV_MIN		3
#define CRG_GATE		BIT(0)
#define CRG_GATE_WE		BIT(16)

/* hblk sysctrl: the sd0 gates at +0 (tmclk 6, hclk 7, clktx 8, bclk 9, aclk 10); its reset at +0x10, bits 11:6 released. */
#define HBLK_GATES		0x0
#define HBLK_SD0_GATES		(BIT(6) | BIT(7) | BIT(8) | BIT(9) | BIT(10))
#define HBLK_RESET		0x10
#define HBLK_SD0_RESET		(0x3f << 6)

/* The vendor area's offset is at 0xE8; MSHC_CTRL and AT_CTRL inside it. */
#define SDHCI_VENDOR_PTR	0xe8
#define MSHC_CTRL		0x08
#define CMD_CONFLICT_CHECK	BIT(0)
#define AT_CTRL			0x40
#define SW_TUNE_EN		BIT(4)
/* The PHY: the card clock's delay line and the sample delay line. */
#define CLKDL_CNFG		0x304
#define CLKDL_UPDATE_DC		BIT(4)
#define CLKDL_EXTDLY		BIT(0)
#define CLKDL_DC		0x308
#define SMPLDL_CNFG		0x30c
#define SMPLDL_BYPASS		BIT(1)
/* One delay element is 55 ps; the line has 128 elements, doubled by EXTDLY. */
#define DELAY_ELEMENT_PS	55
#define DL_ELEMENTS		128

/* PM6125 LDO registers: millivolts at +0x40/+0x41, enable bit 7 at +0x46. */
#define LDO_VSET_LB		0x40
#define LDO_VSET_UB		0x41
#define LDO_EN_CTL		0x46
#define LDO_ENABLE		BIT(7)

/* The pin registers: mux in bits 1:0, drive in 6:4, pull in 9:8. */
#define PIN_MUX			GENMASK(1, 0)
#define PIN_DRIVE		GENMASK(6, 4)
#define PIN_PULL		GENMASK(9, 8)

struct jlq_sdhci_plat {
	struct mmc_config cfg;
	struct mmc mmc;
};

struct jlq_sdhci_priv {
	struct sdhci_host host;	/* first: sdhci's code takes the private data as its host */
	void __iomem *crg;
	u32 crg_clktx;
	u32 crg_bclk;
	void __iomem *hblk;
	u16 vendor;
	ulong rate;
};

/* Reads an LDO's millivolts and enable; returns millivolts or a negative error. */
static int jlq_ldo_read(struct udevice *pmic, u32 base, bool *on)
{
	int lb = pmic_reg_read(pmic, base + LDO_VSET_LB);
	int ub = pmic_reg_read(pmic, base + LDO_VSET_UB);
	int en = pmic_reg_read(pmic, base + LDO_EN_CTL);

	if (lb < 0 || ub < 0 || en < 0)
		return lb < 0 ? lb : ub < 0 ? ub : en;
	*on = en & LDO_ENABLE;
	return (ub & 0xf) << 8 | lb;
}

/* Sets an LDO to mv and enables it, as the stock jlq-regulator driver does. */
static int jlq_ldo_set(struct udevice *pmic, u32 base, int mv)
{
	int ret;

	ret = pmic_reg_write(pmic, base + LDO_VSET_LB, mv & 0xff);
	ret = ret ?: pmic_reg_write(pmic, base + LDO_VSET_UB, (mv >> 8) & 0xf);
	ret = ret ?: pmic_reg_write(pmic, base + LDO_EN_CTL, LDO_ENABLE);
	return ret;
}

static int jlq_sdhci_power(struct udevice *dev)
{
	struct udevice *pmic;
	u32 vmmc[2], vqmmc[2];
	bool on = false;
	int mv, ret;

	ret = uclass_get_device_by_phandle(UCLASS_PMIC, dev, "mind,pmic", &pmic);
	if (ret) {
		printf("JLQ SD: no PMIC (%d), the card supply is left as it is\n", ret);
		return 0;
	}
	if (!dev_read_u32_array(dev, "mind,vqmmc-ldo", vqmmc, 2)) {
		mv = jlq_ldo_read(pmic, vqmmc[0], &on);
		printf("JLQ SD: I/O supply LDO %04x: %d mV, %s\n", vqmmc[0], mv, on ? "on" : "off");
		/* A 3.3 V signalling card needs 2.7 V or more on its I/O. */
		if (mv >= 0 && (mv < 2700 || !on)) {
			ret = jlq_ldo_set(pmic, vqmmc[0], vqmmc[1]);
			mv = jlq_ldo_read(pmic, vqmmc[0], &on);
			printf("JLQ SD: I/O supply set: %d, now %d mV, %s\n", ret, mv, on ? "on" : "off");
		}
	}
	if (!dev_read_u32_array(dev, "mind,vmmc-ldo", vmmc, 2)) {
		mv = jlq_ldo_read(pmic, vmmc[0], &on);
		printf("JLQ SD: card supply LDO %04x: %d mV, %s\n", vmmc[0], mv, on ? "on" : "off");
		if (mv < 0)
			return 0;
		ret = jlq_ldo_set(pmic, vmmc[0], vmmc[1]);
		mdelay(20);
		mv = jlq_ldo_read(pmic, vmmc[0], &on);
		printf("JLQ SD: card supply set: %d, now %d mV, %s\n", ret, mv, on ? "on" : "off");
	}
	return 0;
}

/* Sets the pins as the stock tree does: sd0 function, drive 3, pull-up 1 on CMD and DATA, none on CLK. */
static void jlq_sdhci_pins(struct udevice *dev)
{
	u32 p[3], g[2], pin, v, want;
	void __iomem *reg;

	if (dev_read_u32_array(dev, "mind,pinctrl", p, 3))
		return;
	for (pin = p[1]; pin < p[2]; pin++) {
		reg = (void __iomem *)(ulong)(p[0] + pin * 4);
		v = readl(reg);
		want = (v & ~(PIN_MUX | PIN_DRIVE | PIN_PULL)) | FIELD_PREP(PIN_DRIVE, 3) |
		       FIELD_PREP(PIN_PULL, pin == p[1] ? 0 : 1);
		if (v != want)
			writel(want, reg);
		printf("%s %u:%x>%x", pin == p[1] ? "JLQ SD: pins" : "", pin, v, readl(reg));
	}
	printf("\n");
	if (!dev_read_u32_array(dev, "mind,cd-pin", g, 2)) {
		/* The stock driver's polarity is active low; shown, not used, since broken-cd polls. */
		v = readl((void __iomem *)(ulong)(g[0] + 0x80 + (g[1] / 32) * 4));
		printf("JLQ SD: card detect (GPIO%u) reads %u: %s\n", g[1], (v >> (g[1] % 32)) & 1,
		       (v >> (g[1] % 32)) & 1 ? "no card?" : "card present?");
	}
}

/* Opens the gates and releases the reset before any register of the host is touched. */
static void jlq_sdhci_clocks(struct jlq_sdhci_priv *priv)
{
	u32 v;

	v = readl(priv->hblk + HBLK_GATES);
	printf("JLQ SD: hblk gates %08x, reset %08x; crg clktx %08x, bclk %08x\n", v,
	       readl(priv->hblk + HBLK_RESET), readl(priv->crg + priv->crg_clktx),
	       readl(priv->crg + priv->crg_bclk));
	v = readl(priv->crg + priv->crg_bclk);
	if (!(v & CRG_GATE))
		writel(v | CRG_GATE | CRG_GATE_WE, priv->crg + priv->crg_bclk);
	v = readl(priv->crg + priv->crg_clktx);
	if (!(v & CRG_GATE))
		writel(v | CRG_GATE | CRG_GATE_WE, priv->crg + priv->crg_clktx);
	v = readl(priv->hblk + HBLK_GATES);
	if ((v & HBLK_SD0_GATES) != HBLK_SD0_GATES)
		writel(v | HBLK_SD0_GATES, priv->hblk + HBLK_GATES);
	udelay(10);
	v = readl(priv->hblk + HBLK_RESET);
	if ((v & HBLK_SD0_RESET) != HBLK_SD0_RESET)
		writel(v | HBLK_SD0_RESET, priv->hblk + HBLK_RESET);
	udelay(10);
	printf("JLQ SD: now hblk gates %08x, reset %08x; crg clktx %08x, bclk %08x\n",
	       readl(priv->hblk + HBLK_GATES), readl(priv->hblk + HBLK_RESET),
	       readl(priv->crg + priv->crg_clktx), readl(priv->crg + priv->crg_bclk));
}

/* Called by sdhci_set_clock with the card clock stopped: sets top_crg's divider and the PHY's delay. */
static int jlq_sdhci_set_card_clock(struct sdhci_host *host, u32 clock, bool enable)
{
	struct jlq_sdhci_priv *priv = container_of(host, struct jlq_sdhci_priv, host);
	u32 div, v, drive;
	u16 ctrl2;

	if (enable || !clock)
		return 0;
	div = DIV_ROUND_UP(JLQ_PLL_COMM, clock);
	div = clamp_t(u32, div - 1, CRG_DIV_MIN, CRG_DIV_MASK);
	v = readl(priv->crg + priv->crg_clktx);
	v &= ~(CRG_DIV_MASK << CRG_DIV_SHIFT);
	v |= div << CRG_DIV_SHIFT | CRG_DIV_MASK << CRG_DIV_WE_SHIFT;
	writel(v, priv->crg + priv->crg_clktx);
	udelay(10);
	v = readl(priv->crg + priv->crg_clktx);
	if (((v >> CRG_DIV_SHIFT) & CRG_DIV_MASK) != div)
		printf("JLQ SD: top_crg %03x reads %08x, not divider %u\n", priv->crg_clktx, v, div);
	priv->rate = JLQ_PLL_COMM / (div + 1);
	/* No SDHCI divider: sdhci_set_clock then programs divider 0, the card clock as it comes. */
	host->max_clk = priv->rate;

	/* The stock driver's drive delay: half a clock period in 55 ps elements, at most 255. */
	drive = (1000000000UL / (priv->rate / 1000) / DELAY_ELEMENT_PS + 1) / 2;
	drive = min_t(u32, drive, DL_ELEMENTS * 2 - 1);
	v = (drive - 1) >= DL_ELEMENTS ? CLKDL_EXTDLY : 0;
	writel(v | CLKDL_UPDATE_DC, host->ioaddr + CLKDL_CNFG);
	writel((drive - 1) & (DL_ELEMENTS - 1), host->ioaddr + CLKDL_DC);
	writel(v, host->ioaddr + CLKDL_CNFG);
	/* Tuning off, software tuning selected, the sample delay line bypassed. */
	ctrl2 = sdhci_readw(host, SDHCI_HOST_CONTROL2);
	ctrl2 &= ~(SDHCI_CTRL_TUNED_CLK | SDHCI_CTRL_EXEC_TUNING);
	sdhci_writew(host, ctrl2, SDHCI_HOST_CONTROL2);
	sdhci_writel(host, sdhci_readl(host, priv->vendor + AT_CTRL) | SW_TUNE_EN, priv->vendor + AT_CTRL);
	sdhci_writel(host, SMPLDL_BYPASS, SMPLDL_CNFG);
	/* The command conflict check stays on at 100 MHz and below. */
	sdhci_writeb(host, sdhci_readb(host, priv->vendor + MSHC_CTRL) | CMD_CONFLICT_CHECK,
		     priv->vendor + MSHC_CTRL);
	printf("JLQ SD: card clock %lu Hz (divider %u), drive delay %u\n", priv->rate, div, drive);
	return 0;
}

static const struct sdhci_ops jlq_sdhci_ops = {
	.config_dll = jlq_sdhci_set_card_clock,
};

/* The first commands of each boot are shown with their result and the host's state: the card's bring-up on screen. */
#define TRACE_CMDS	28
static int traced __section(".data");

static int jlq_sdhci_send_cmd(struct udevice *dev, struct mmc_cmd *cmd, struct mmc_data *data)
{
	struct jlq_sdhci_priv *priv = dev_get_priv(dev);
	struct sdhci_host *host = &priv->host;
	int ret = sdhci_ops.send_cmd(dev, cmd, data);

	if (traced < TRACE_CMDS) {
		traced++;
		printf("SD CMD%u %08x: %d resp %08x present %08x\n", cmd->cmdidx, cmd->cmdarg, ret,
		       ret ? 0 : cmd->response[0], sdhci_readl(host, SDHCI_PRESENT_STATE));
	}
	return ret;
}

static int jlq_sdhci_set_ios(struct udevice *dev)
{
	struct jlq_sdhci_priv *priv = dev_get_priv(dev);
	struct sdhci_host *host = &priv->host;
	struct mmc *mmc = mmc_get_mmc_dev(dev);
	int ret = sdhci_ops.set_ios(dev);

	if (traced < TRACE_CMDS)
		printf("SD ios %u Hz %u bit: %d; clock %04x power %02x ctrl %02x ctrl2 %04x\n", mmc->clock,
		       mmc->bus_width, ret, sdhci_readw(host, SDHCI_CLOCK_CONTROL),
		       sdhci_readb(host, SDHCI_POWER_CONTROL), sdhci_readb(host, SDHCI_HOST_CONTROL),
		       sdhci_readw(host, SDHCI_HOST_CONTROL2));
	return ret;
}

/* sdhci's own operations, with the two above in their place; filled at bind. */
static struct dm_mmc_ops jlq_mmc_ops __section(".data");

static int jlq_sdhci_probe(struct udevice *dev)
{
	struct jlq_sdhci_plat *plat = dev_get_plat(dev);
	struct mmc_uclass_priv *upriv = dev_get_uclass_priv(dev);
	struct jlq_sdhci_priv *priv = dev_get_priv(dev);
	struct sdhci_host *host = &priv->host;
	u32 crg[3], hblk;
	fdt_addr_t base;
	int ret;

	base = dev_read_addr(dev);
	if (base == FDT_ADDR_T_NONE)
		return -EINVAL;
	if (base == JLQ_EMMC_HOST) {
		printf("JLQ SD: %s is the eMMC host; this build never drives it\n", dev->name);
		return -EPERM;
	}
	if (dev_read_u32_array(dev, "mind,top-crg", crg, 3) || dev_read_u32(dev, "mind,hblk", &hblk))
		return -EINVAL;
	priv->crg = (void __iomem *)(ulong)crg[0];
	priv->crg_clktx = crg[1];
	priv->crg_bclk = crg[2];
	priv->hblk = (void __iomem *)(ulong)hblk;

	jlq_sdhci_power(dev);
	jlq_sdhci_pins(dev);
	jlq_sdhci_clocks(priv);

	host->name = dev->name;
	host->ioaddr = (void __iomem *)base;
	host->ops = &jlq_sdhci_ops;
	host->quirks = SDHCI_QUIRK_WAIT_SEND_CMD;
	priv->vendor = readw(host->ioaddr + SDHCI_VENDOR_PTR);
	printf("JLQ SD: host version %04x, vendor area %03x (MSHC %08x type %08x), caps %08x %08x\n",
	       readw(host->ioaddr + SDHCI_HOST_VERSION), priv->vendor,
	       readl(host->ioaddr + priv->vendor), readl(host->ioaddr + priv->vendor + 4),
	       readl(host->ioaddr + SDHCI_CAPABILITIES), readl(host->ioaddr + SDHCI_CAPABILITIES_1));

	ret = mmc_of_parse(dev, &plat->cfg);
	if (ret)
		return ret;
	host->bus_width = dev_read_u32_default(dev, "bus-width", 4);
	/* Until the first clock is set the card clock is unknown; 25 MHz bounds f_max. */
	host->max_clk = dev_read_u32_default(dev, "max-frequency", 25000000);
	host->mmc = &plat->mmc;
	host->mmc->priv = host;
	host->mmc->dev = dev;
	upriv->mmc = host->mmc;

	ret = sdhci_setup_cfg(&plat->cfg, host, host->max_clk, 400000);
	if (ret)
		return ret;
	/* No programmable clock mode: the SDHCI divider stays 0. */
	host->clk_mul = 0;
	return sdhci_probe(dev);
}

static int jlq_sdhci_bind(struct udevice *dev)
{
	struct jlq_sdhci_plat *plat = dev_get_plat(dev);

	jlq_mmc_ops = sdhci_ops;
	jlq_mmc_ops.send_cmd = jlq_sdhci_send_cmd;
	jlq_mmc_ops.set_ios = jlq_sdhci_set_ios;
	return sdhci_bind(dev, &plat->mmc, &plat->cfg);
}

static const struct udevice_id jlq_sdhci_ids[] = {
	{ .compatible = "jlq,sdhci-jlq" },
	{ }
};

U_BOOT_DRIVER(jlq_sdhci) = {
	.name		= "jlq_sdhci",
	.id		= UCLASS_MMC,
	.of_match	= jlq_sdhci_ids,
	.ops		= &jlq_mmc_ops,
	.bind		= jlq_sdhci_bind,
	.probe		= jlq_sdhci_probe,
	.priv_auto	= sizeof(struct jlq_sdhci_priv),
	.plat_auto	= sizeof(struct jlq_sdhci_plat),
};
