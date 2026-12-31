// SPDX-License-Identifier: GPL-2.0
/* Link the same read-only selector against the build's host libfdt. */
#include <assert.h>
#include <stdio.h>
#include <libfdt.h>
#include "files/board/jlq/jr510/speaker.h"

static unsigned long long storage[131072];

static void check(const void *tree, const char *expected)
{
	const char *result = speaker_description(tree);

	printf("I2C4@58 %s (expected %s)\n", result, expected);
	assert(!strcmp(result, expected));
}

int main(int argc, char **argv)
{
	void *f = storage;
	int bus, node, other;
	fdt32_t reg[] = {cpu_to_fdt32(0x34503000), cpu_to_fdt32(0x1000)};

	if (argc == 3) {
		FILE *in = fopen(argv[1], "rb");
		size_t size;

		assert(in);
		size = fread(f, 1, sizeof(storage), in);
		assert(feof(in) && !ferror(in));
		fclose(in);
		assert(!fdt_check_full(f, size));
		check(f, argv[2]);
		return 0;
	}
	assert(argc == 1);
	check(NULL, "unknown");
	assert(!fdt_create_empty_tree(f, sizeof(storage)));
	check(f, "unknown");
	assert(!fdt_setprop_string(f, 0, "compatible", "jlq,jr510"));
	bus = fdt_add_subnode(f, 0, "soc@0");
	assert(bus >= 0);
	bus = fdt_add_subnode(f, bus, "i2c@34503000");
	assert(bus >= 0);
	assert(!fdt_setprop_string(f, bus, "compatible", "snps,designware-i2c"));
	assert(!fdt_setprop(f, bus, "reg", reg, sizeof(reg)));
	node = fdt_add_subnode(f, bus, "pa@58");
	assert(node >= 0);
	assert(!fdt_setprop_string(f, node, "compatible", "awinic,aw87xxx_pa"));
	assert(!fdt_setprop_u32(f, node, "reg", 0x59));
	check(f, "unknown");
	assert(!fdt_setprop_u32(f, node, "reg", 0x58));
	check(f, "aw87xxx");
	assert(!fdt_setprop_string(f, node, "status", "disabled"));
	check(f, "unknown");
	assert(!fdt_setprop_string(f, node, "status", "okay"));
	other = fdt_add_subnode(f, bus, "other@58");
	assert(other >= 0);
	assert(!fdt_setprop_u32(f, other, "reg", 0x58));
	assert(!fdt_setprop_string(f, other, "compatible", "awinic,aw87xxx_pa"));
	check(f, "unknown");
	assert(!fdt_del_node(f, other));
	node = fdt_subnode_offset(f, bus, "pa@58");
	assert(!fdt_setprop_string(f, node, "compatible", "si,sia81xx-i2c"));
	check(f, "unknown");
	assert(!fdt_setprop_u32(f, node, "si,sia81xx-dev", 23));
	check(f, "unknown");
	other = fdt_add_subnode(f, 0, "speaker");
	assert(other >= 0);
	assert(!fdt_setprop_u32(f, other, "phandle", 23));
	assert(!fdt_setprop_string(f, other, "compatible", "si,sia81xx"));
	assert(!fdt_setprop_string(f, other, "si,sia81xx_type", "unknown"));
	check(f, "unknown");
	assert(!fdt_setprop_string(f, other, "si,sia81xx_type", "sia8152"));
	check(f, "sia8152");
	assert(!fdt_setprop_string(f, other, "status", "disabled"));
	check(f, "unknown");
	return 0;
}
