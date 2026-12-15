/* SPDX-License-Identifier: GPL-2.0 */
/* Exercise the SD handoff with the actual compiled board tree. */
#include <assert.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>
#include <libfdt.h>
#include "files/board/jlq/jr510/sd_tree.h"

static uint64_t source[4096], tree[4096];

static void restore(void)
{
	assert(!fdt_open_into(source, tree, sizeof(tree)));
}

int main(int argc, char **argv)
{
	int n;
	size_t len = fread(source, 1, sizeof(source), stdin);

	assert(argc == 2 && len && !fdt_check_full(source, len));
	assert(!sd_serial(NULL) && !sd_serial("") && !sd_serial("id#") && sd_serial("id0"));
	assert(!sd_serial("123456789012345678901234567890123"));
	restore();
	assert(!fdt_pack(tree));
	assert(sd_tree(tree, 0, true, "id0") < 0);
	restore();
	assert(!fdt_del_node(tree, fdt_path_offset(tree, "/mmc@34456000")));
	assert(sd_tree(tree, 0, true, "id0") < 0);
	restore();
	n = fdt_path_offset(tree, "/usb@30740000");
	assert(!fdt_setprop_empty(tree, n, "mind,usb-host"));
	assert(sd_tree(tree, 0, true, "id0") < 0);
	restore();
	assert(sd_tree(tree, 0, true, "") == 0);
	assert(sd_tree(tree, 0, true, "id0") < 0);
	restore();
	if (!strcmp(argv[1], "usb"))
		assert(sd_tree(tree, 1797344000, true, "id0") == 1);
	else
		assert(sd_tree(tree, 0, false, "id0") == 0);
	assert(fwrite(tree, 1, fdt_totalsize(tree), stdout) == fdt_totalsize(tree));
	return 0;
}
