/* SPDX-License-Identifier: GPL-2.0 */
/* Mark the controller, panel and GPIO together only after the bus checks (100005-MOB-0066). */
#ifndef MIND_TOUCH_TREE_H
#define MIND_TOUCH_TREE_H

static int touch_tree(void *blob, unsigned long hz)
{
	const char *path[] = { "/spi@34102000", "/spi@34102000/touchscreen@0", "/gpio@3450d000" };
	const char *compat[] = { "jlq,jlq-spi", "novatek,NVT-ts-spi", "jlq,jr510-gpio" };
	int node, i;

	if (!hz)
		return 0;
	if (hz != 80000000)
		return -1;
	for (i = 0; i < 3; i++) {
		node = fdt_path_offset(blob, path[i]);
		if (node < 0 || fdt_node_check_compatible(blob, node, compat[i]) ||
		    fdt_setprop_string(blob, node, "status", "okay"))
			return -1;
	}
	node = fdt_path_offset(blob, path[0]);
	return node < 0 ? -1 : fdt_setprop_u32(blob, node, "clock-frequency", hz);
}
#endif
