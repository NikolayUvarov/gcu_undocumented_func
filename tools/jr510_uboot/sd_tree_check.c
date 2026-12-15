/* SPDX-License-Identifier: GPL-2.0 */
/* Exercise the SD handoff with the actual compiled board tree. */
#include <assert.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>
#include <libfdt.h>
#include "files/board/jlq/jr510/sd_tree.h"

#ifdef CHECK_PAIRED
struct mind_range { uint64_t base, size; bool nomap; };
#define RADIO_INPUT 0xb8000000UL
#define RADIO_SIZE 0xa00000UL
#include "files/board/jlq/jr510/wcn_handoff.h"
#include "files/board/jlq/jr510/sd_radio_tree.h"
#include "files/board/jlq/jr510/touch_tree.h"
#endif

static uint64_t source[4096], tree[4096];

static void restore(void)
{
	assert(!fdt_open_into(source, tree, sizeof(tree)));
}

#ifdef CHECK_PAIRED
static void paired_radio(bool enabled)
{
	struct mind_range kept[] = {
		{ 0x80000000, 0x8000000, true }, { 0x88000000, 0x200000, true },
		{ 0x88300000, 0x200000, true }, { 0x88700000, 0x200000, true },
		{ 0x90200000, 0x5000000, true },
	};
	enum wcn_phase phase = WCN_OFF;
	const char *path = "/wcn-input@b8000000";
	const fdt32_t *reg;
	int n, len;

	assert(radio_tree(tree, &phase, true) < 0);
	phase = WCN_AUTHENTICATED;
	assert(radio_tree(tree, &phase, false) < 0);
	assert(radio_tree(tree, &phase, true) < 0);
	phase = WCN_AUTHENTICATED;
	n = fdt_add_subnode(tree, 0, "unexpected");
	assert(n >= 0 && !fdt_setprop_string(tree, n, "compatible", "mind,jr510-wcn-input-v1"));
	assert(radio_tree(tree, &phase, true) < 0);
	restore();
	if (enabled) {
		phase = WCN_AUTHENTICATED;
		assert(!radio_tree(tree, &phase, wcn_reserved(kept, 5)));
		assert(phase == WCN_BLOCKED && radio_tree(tree, &phase, true) < 0);
		n = fdt_path_offset(tree, path);
		assert(n >= 0 && !fdt_node_check_compatible(tree, n, "mind,jr510-wcn-input-v1"));
		reg = fdt_getprop(tree, n, "reg", &len);
		assert(reg && len == 16 && !reg[0] && !reg[2]);
		assert(fdt32_to_cpu(reg[1]) == RADIO_INPUT && fdt32_to_cpu(reg[3]) == RADIO_SIZE);
	} else {
		assert(fdt_path_offset(tree, path) == -FDT_ERR_NOTFOUND);
		assert(fdt_path_offset(tree, "/wifi@2c800000") == -FDT_ERR_NOTFOUND);
	}
}

static void paired_touch(bool enabled)
{
	const char *paths[] = { "/spi@34102000", "/spi@34102000/touchscreen@0", "/gpio@3450d000" };
	const fdt32_t *clock;
	int i, n, len;

	assert(touch_tree(tree, 79999999) < 0);
	assert(!touch_tree(tree, enabled ? 80000000 : 0));
	for (i = 0; i < 3; i++) {
		n = fdt_path_offset(tree, paths[i]);
		assert(n >= 0);
		assert(!strcmp(fdt_getprop(tree, n, "status", NULL), enabled ? "okay" : "disabled"));
	}
	n = fdt_path_offset(tree, paths[0]);
	clock = fdt_getprop(tree, n, "clock-frequency", &len);
	assert(enabled ? clock && len == 4 && fdt32_to_cpu(*clock) == 80000000 : !clock);
}
#endif

int main(int argc, char **argv)
{
	int n;
	size_t len = fread(source, 1, sizeof(source), stdin);

	assert(len && !fdt_check_full(source, len));
#ifdef CHECK_PAIRED
	assert(argc == 4);
#else
	assert(argc == 2);
#endif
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
#ifdef CHECK_PAIRED
	paired_radio(!strcmp(argv[2], "wcn"));
#endif
	if (!strcmp(argv[1], "usb"))
		assert(sd_tree(tree, 1797344000, true, "id0") == 1);
	else
		assert(sd_tree(tree, 0, false, "id0") == 0);
#ifdef CHECK_PAIRED
	paired_touch(!strcmp(argv[3], "touch"));
	assert(!fdt_pack(tree));
#endif
	assert(fwrite(tree, 1, fdt_totalsize(tree), stdout) == fdt_totalsize(tree));
	return 0;
}
