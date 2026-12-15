/* SPDX-License-Identifier: GPL-2.0 */
/* Only the checked, independent SD path may emit these boot properties (100005-MOB-0063). */
#ifndef JR510_SD_TREE_H
#define JR510_SD_TREE_H

static bool sd_serial(const char *s)
{
	unsigned int i;

	if (!s || !*s)
		return false;
	for (i = 0; s[i]; i++)
		if (i >= 32 || !((s[i] >= '0' && s[i] <= '9') || (s[i] >= 'A' && s[i] <= 'Z') ||
				 (s[i] >= 'a' && s[i] <= 'z')))
			return false;
	return true;
}

/* A missing cable cannot be tested by PHY readiness. An unprepared USB core stays disabled. */
static int sd_tree(void *blob, unsigned int utc, bool gadget, const char *serial)
{
	int n = fdt_path_offset(blob, "/mmc@34456000");

	if (n < 0 || fdt_node_check_compatible(blob, n, "jlq,sdhci-jlq") ||
	    fdt_setprop_string(blob, n, "status", "okay"))
		return -1;
	n = fdt_path_offset(blob, "/chosen");
	if (n < 0 || fdt_getprop(blob, n, "mind,sd-autoboot", NULL) ||
	    fdt_getprop(blob, n, "mind,pmic-utc", NULL) || fdt_getprop(blob, n, "rng-seed", NULL) ||
	    fdt_setprop_empty(blob, n, "mind,sd-autoboot") ||
	    (utc && fdt_setprop_u32(blob, n, "mind,pmic-utc", utc)))
		return -1;
	n = fdt_path_offset(blob, "/usb@30740000");
	if (n < 0)
		return 0;
	if (fdt_getprop(blob, n, "mind,usb-host", NULL) || fdt_getprop(blob, n, "mind,usb-gadget", NULL) ||
	    fdt_getprop(blob, n, "mind,bench-utc", NULL))
		return -1;
	if (!gadget || !sd_serial(serial) || fdt_node_check_compatible(blob, n, "jlq,dwc2-usb") ||
	    fdt_setprop_string(blob, n, "mind,usb-gadget", serial) ||
	    fdt_setprop_string(blob, n, "status", "okay"))
		return 0;
	return 1;
}

#endif
