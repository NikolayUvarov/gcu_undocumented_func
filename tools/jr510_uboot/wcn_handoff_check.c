/* SPDX-License-Identifier: GPL-2.0 */
/* Use the pinned build's frost DTB and libfdt to check the optional WCN nodes. */
#include <assert.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>
#include <libfdt.h>

struct mind_range { uint64_t base, size; bool nomap; };
#include "files/board/jlq/jr510/wcn_handoff.h"

static struct mind_range kept[] = {
	{ 0x80000000, 0x8000000, true }, { 0x88000000, 0x200000, true },
	{ 0x88300000, 0x200000, true }, { 0x88700000, 0x200000, true },
	{ 0x90200000, 0x5000000, true }, { 0x88300000, 0x200000, true },
};
static uint64_t source[4096], tree[4096];

static void restore(void)
{
	assert(!fdt_open_into(source, tree, sizeof(tree)));
}

int main(void)
{
	enum wcn_phase phase = WCN_OFF;
	int i;
	size_t size = fread(source, 1, sizeof(source), stdin);

	assert(size && !fdt_check_full(source, size));
	assert(wcn_reserved(kept, 5) && !wcn_reserved(kept, 6));
	for (i = 0; i < 5; i++) {
		kept[i].nomap = false;
		assert(!wcn_reserved(kept, 5));
		kept[i].nomap = true;
		kept[i].size++;
		assert(!wcn_reserved(kept, 5));
		kept[i].size--;
	}
	restore();
	assert(wcn_board(tree));
	assert(!wcn_publish(tree, &phase, true));
	assert(fdt_path_offset(tree, "/wifi@2c800000") == -FDT_ERR_NOTFOUND);
	phase = WCN_AUTHENTICATED;
	assert(wcn_publish(tree, &phase, false) < 0);
	assert(wcn_publish(tree, &phase, true) < 0);
	assert(!fdt_setprop_string(tree, 0, "compatible", "jlq,jr510"));
	phase = WCN_AUTHENTICATED;
	assert(wcn_publish(tree, &phase, true) < 0);
	restore();
	assert(!fdt_setprop_u32(tree, 0, "#address-cells", 1));
	phase = WCN_AUTHENTICATED;
	assert(wcn_publish(tree, &phase, true) < 0);
	restore();
	assert(!fdt_pack(tree));
	phase = WCN_AUTHENTICATED;
	assert(wcn_publish(tree, &phase, true) == -FDT_ERR_NOSPACE);
	restore();
	phase = WCN_AUTHENTICATED;
	assert(!wcn_publish(tree, &phase, true));
	assert(wcn_publish(tree, &phase, true) < 0);
	phase = WCN_AUTHENTICATED;
	assert(wcn_publish(tree, &phase, true) == -FDT_ERR_EXISTS);
	i = fdt_path_offset(tree, "/wifi@2c800000");
	assert(i >= 0 && fdt_getprop(tree, i, "mind,modem-authenticated-v1", NULL));
	assert(!fdt_pack(tree));
	assert(fwrite(tree, 1, fdt_totalsize(tree), stdout) == fdt_totalsize(tree));
	return 0;
}
