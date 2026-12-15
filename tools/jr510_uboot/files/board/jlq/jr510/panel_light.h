/* SPDX-License-Identifier: GPL-2.0 */
/* Restore the BOE NT36525B level before lending the FIFO to pmic_keys (100005-MOB-0070). */
#ifndef MIND_PANEL_LIGHT_H
#define MIND_PANEL_LIGHT_H

static bool panel_wait(unsigned int mask, unsigned int want)
{
	unsigned int i, status;

	for (i = 0; i < 100000; i++) {
		status = panel_read(0x74);
		if (status == ~0U || !status)
			return false;
		if ((status & mask) == want)
			return true;
	}
	return false;
}

static bool panel_light(void)
{
	/* Generic FF 10, FB 01, then DCS 51 04 00 (1024 of 2047), as in pmic_keys. */
	const unsigned int packets[][2] = { { 0x10ff, 0x229 }, { 0x01fb, 0x229 }, { 0x0451, 0x339 } };
	int i;

	if (panel_read(0x68) != 0x010f7f00 || !panel_wait(15, 5))
		return false;
	for (i = 0; i < 3; i++) {
		panel_write(0x70, packets[i][0]);
		if (!panel_wait(10, 0))
			return false;
		panel_write(0x6c, packets[i][1]);
		if (!panel_wait(15, 5))
			return false;
	}
	return true;
}

static int panel_tree(void *blob, unsigned long hz)
{
	const fdt32_t *reg;
	const char *status;
	int n, len;

	n = fdt_path_offset(blob, "/dsi@30620000");
	if (n < 0 || fdt_node_check_compatible(blob, n, "jlq,dw-mipi-dsi"))
		return -1;
	reg = fdt_getprop(blob, n, "reg", &len);
	if (!reg || len != 16 || reg[0] || reg[2] ||
	    fdt32_to_cpu(reg[1]) != 0x30620000 || fdt32_to_cpu(reg[3]) != 0x1000)
		return -1;
	status = fdt_getprop(blob, n, "status", &len);
	if (!status || len != sizeof("disabled") || memcmp(status, "disabled", len))
		return -1;
	if (hz != 80000000 || !panel_light())
		return 0;
	return fdt_setprop_string(blob, n, "status", "okay");
}
#endif
