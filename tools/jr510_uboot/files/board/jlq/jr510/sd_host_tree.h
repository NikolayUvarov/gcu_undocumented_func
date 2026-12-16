/* SPDX-License-Identifier: GPL-2.0 */
/* Admit only the disabled frost DWC2 after sd_tree's local handoff. */
#ifndef FROST_SD_HOST_TREE_H
#define FROST_SD_HOST_TREE_H
static int sd_host_tree(void *blob)
{
	const fdt32_t *reg;
	int n = fdt_path_offset(blob, "/usb@30740000"), len;
	const char *status;

	if (n < 0 || fdt_node_check_compatible(blob, n, "jlq,dwc2-usb") ||
	    fdt_getprop(blob, n, "mind,usb-host", NULL) || fdt_getprop(blob, n, "mind,usb-gadget", NULL) ||
	    fdt_getprop(blob, n, "mind,bench-utc", NULL))
		return -1;
	status = fdt_getprop(blob, n, "status", &len);
	if (!status || len != 9 || memcmp(status, "disabled", 9))
		return -1;
	reg = fdt_getprop(blob, n, "reg", &len);
	if (!reg || len != 16 || reg[0] || fdt32_to_cpu(reg[1]) != 0x30740000 ||
	    reg[2] || fdt32_to_cpu(reg[3]) != 0x40000)
		return -1;
	return fdt_setprop_empty(blob, n, "mind,usb-host") || fdt_setprop_string(blob, n, "status", "okay") ? -1 : 0;
}
#endif
