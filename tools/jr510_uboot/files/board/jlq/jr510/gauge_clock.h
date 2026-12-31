// SPDX-License-Identifier: GPL-2.0+
/* I2C6 on frost, with the firmware's pin mux and no run-time clock grant. */
static bool mind_gauge_fixup(void *blob)
{
	const unsigned long pclk = 0x345111c0, clock = 0x34511124;
	const unsigned long base = 0x30706000;
	int node = fdt_path_offset(blob, "/i2c@30706000");
	unsigned int bus, source;

	if (node < 0 || fdt_node_check_compatible(blob, node, "jlq,jr510-i2c6") ||
	    fdt_setprop_string(blob, node, "status", "disabled"))
		return false;

	bus = readl(pclk) & 2;
	source = readl(clock) & 7;
	writel(0x20002, pclk);
	writel(0x70003, clock);
	udelay(10);
	if ((readl(pclk) & 2) && (readl(clock) & 7) == 3 &&
	    readl(base + 0xfc) == 0x44570140 && !(readl(base + 0x70) & 1) &&
	    !fdt_setprop_empty(blob, node, "mind,clock-ready") &&
	    !fdt_setprop_string(blob, node, "status", "okay"))
		return true;

	writel(0x70000 | source, clock);
	writel(0x20000 | bus, pclk);
	return false;
}
