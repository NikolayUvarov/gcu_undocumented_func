// SPDX-License-Identifier: GPL-2.0
/* The OEM tree describes a speaker route. It cannot establish the silicon ID. */
static bool speaker_enabled(const void *tree, int node)
{
	int len;
	const char *s = fdt_getprop(tree, node, "status", &len);

	if (!s)
		return len == -FDT_ERR_NOTFOUND;
	return (len == 5 && !memcmp(s, "okay", 5)) || (len == 3 && !memcmp(s, "ok", 3));
}

static const char *speaker_description(const void *tree)
{
	const char *route = NULL;
	int bus, node, len;
	const fdt32_t *reg;

	if (!tree || fdt_node_check_compatible(tree, 0, "jlq,jr510"))
		return "unknown";

	bus = fdt_path_offset(tree, "/soc@0/i2c@34503000");
	if (bus < 0 || fdt_node_check_compatible(tree, bus, "snps,designware-i2c") ||
	    !speaker_enabled(tree, bus))
		return "unknown";
	reg = fdt_getprop(tree, bus, "reg", &len);
	if (!reg || len != 8 || fdt32_to_cpu(reg[0]) != 0x34503000 || fdt32_to_cpu(reg[1]) != 0x1000)
		return "unknown";

	fdt_for_each_subnode(node, tree, bus) {
		bool aw, sia;

		if (!speaker_enabled(tree, node))
			continue;
		reg = fdt_getprop(tree, node, "reg", &len);
		if (!reg || len < 4 || fdt32_to_cpu(*reg) != 0x58)
			continue;
		if (len != 4 || route)
			return "unknown";
		aw = !fdt_node_check_compatible(tree, node, "awinic,aw87xxx_pa");
		sia = !fdt_node_check_compatible(tree, node, "si,sia81xx-i2c");
		if (aw == sia)
			return "unknown";
		if (sia) {
			const fdt32_t *link = fdt_getprop(tree, node, "si,sia81xx-dev", &len);
			const char *type;
			int pa;

			if (!link || len != 4)
				return "unknown";
			pa = fdt_node_offset_by_phandle(tree, fdt32_to_cpu(*link));
			if (pa < 0 || !speaker_enabled(tree, pa) ||
			    fdt_node_check_compatible(tree, pa, "si,sia81xx"))
				return "unknown";
			type = fdt_getprop(tree, pa, "si,sia81xx_type", &len);
			if (!type || len != 8 || memcmp(type, "sia8152", 8))
				return "unknown";
		}
		route = aw ? "aw87xxx" : "sia8152";
	}
	return route && node == -FDT_ERR_NOTFOUND ? route : "unknown";
}
