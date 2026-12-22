/* SPDX-License-Identifier: GPL-2.0 */
/* Xiaomi frost SH366101 on DesignWare I2C6. Only SMBus Read Word for voltage and charge. */
#ifndef FROST_GAUGE_H
#define FROST_GAUGE_H
#define GAUGE_BASE 0x30706000UL

static bool gauge_enable(unsigned int on)
{
	int i;

	writel(on, GAUGE_BASE + 0x6c);
	for (i = 0; i < 200; i++) {
		if ((readl(GAUGE_BASE + 0x9c) & 1) == on)
			return true;
		udelay(25);
	}
	return false;
}

static int gauge_word(unsigned int reg)
{
	unsigned int i, bytes = 0, value = 0;

	if (reg != 4 && reg != 0x1c)
		return -1;
	writel(reg, GAUGE_BASE + 0x10);
	writel(0x500, GAUGE_BASE + 0x10);
	writel(0x300, GAUGE_BASE + 0x10);
	for (i = 0; i < 800; i++) {
		if (readl(GAUGE_BASE + 0x34) & 0x40) {
			readl(GAUGE_BASE + 0x54);
			return -1;
		}
		if (bytes < 2 && (readl(GAUGE_BASE + 0x70) & 8)) {
			value |= (readl(GAUGE_BASE + 0x10) & 255) << (8 * bytes);
			bytes++;
		}
		if (bytes == 2 && !(readl(GAUGE_BASE + 0x70) & 0x20))
			return value;
		udelay(25);
	}
	return -1;
}

static int gauge_percent(void)
{
	const unsigned long pclk = 0x345111c0, clock = 0x34511124;
	unsigned int bus = readl(pclk) & 2, source = readl(clock) & 7;
	int mv, level = -1;

	/* Only I2C6's write enables. Keep the firmware's pin mux and leave the charger on I2C4 alone. */
	writel(0x20002, pclk);
	writel(0x70003, clock);
	udelay(10);
	if (!(readl(pclk) & 2) || (readl(clock) & 7) != 3 ||
	    readl(GAUGE_BASE + 0xfc) != 0x44570140 ||
	    (readl(GAUGE_BASE + 0x70) & 1) || !gauge_enable(0))
		goto out;
	writel(0x63, GAUGE_BASE);
	writel(0x60, GAUGE_BASE + 0x14);
	writel(0x70, GAUGE_BASE + 0x18);
	writel(0, GAUGE_BASE + 0x30);
	writel(0x55, GAUGE_BASE + 0x04);
	readl(GAUGE_BASE + 0x40);
	if (gauge_enable(1)) {
		mv = gauge_word(4);
		if (mv >= 2000 && mv <= 5000)
			level = gauge_word(0x1c);
	}
	if (!gauge_enable(0))
		level = -1;
out:
	writel(0x70000 | source, clock);
	writel(0x20000 | bus, pclk);
	return level >= 0 && level <= 100 ? level : -1;
}
#endif
