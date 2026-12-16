/* SPDX-License-Identifier: GPL-2.0 */
/* Reuse KRN-0383's exact private input node and require a fresh authenticated modem. */
#ifndef JR510_SD_RADIO_TREE_H
#define JR510_SD_RADIO_TREE_H

static int radio_tree(void *blob, enum wcn_phase *phase, bool ready)
{
	const char *compat = "mind,jr510-wcn-input-v1";
	fdt32_t reg[] = { 0, cpu_to_fdt32(RADIO_INPUT), 0, cpu_to_fdt32(RADIO_SIZE) };
	int n;

	if (*phase != WCN_AUTHENTICATED || wcn_publish(blob, phase, ready) ||
	    fdt_node_offset_by_compatible(blob, -1, compat) != -FDT_ERR_NOTFOUND)
		return -1;
	n = fdt_add_subnode(blob, 0, "wcn-input@b8000000");
	if (n < 0 || fdt_setprop_string(blob, n, "compatible", compat) ||
	    fdt_setprop(blob, n, "reg", reg, sizeof(reg)) || fdt_setprop_string(blob, n, "status", "okay"))
		return -1;
	return 0;
}
#endif
