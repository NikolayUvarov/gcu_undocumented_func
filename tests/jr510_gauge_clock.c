// SPDX-License-Identifier: GPL-2.0+
// Fault injection for the frost loader's I2C6 handoff, without hardware.
#include <assert.h>
#include <stdbool.h>
#include <string.h>
#include <stdio.h>

enum { OK, MISSING, WRONG, DISABLE, PCLK, CLOCK, ID, BUSY, MARK, ENABLE };
static int fault, writes, controller;
static unsigned int bus, source;
static bool active, marked, waited;

static int fdt_path_offset(void *p, const char *name)
{
	assert(p && !strcmp(name, "/i2c@30706000"));
	return fault == MISSING ? -1 : 1;
}
static int fdt_node_check_compatible(void *p, int n, const char *name)
{
	assert(p && n == 1 && !strcmp(name, "jlq,jr510-i2c6"));
	return fault == WRONG;
}
static int fdt_setprop_string(void *p, int n, const char *key, const char *value)
{
	assert(p && n == 1 && !strcmp(key, "status"));
	if (!strcmp(value, "disabled")) return fault == DISABLE;
	assert(!strcmp(value, "okay") && marked);
	active = fault != ENABLE;
	return !active;
}
static int fdt_setprop_empty(void *p, int n, const char *key)
{
	assert(p && n == 1 && !strcmp(key, "mind,clock-ready") && controller == 2);
	marked = fault != MARK;
	return !marked;
}
static void udelay(int delay) { assert(delay == 10); waited = true; }
static unsigned int readl(unsigned long reg)
{
	if (reg == 0x345111c0) return fault == PCLK && writes == 2 ? 0 : bus;
	if (reg == 0x34511124) return fault == CLOCK && writes == 2 ? 0 : source;
	assert(waited && bus == 2 && source == 3 && fault != PCLK && fault != CLOCK);
	controller++;
	if (reg == 0x307060fc) return fault == ID ? 0 : 0x44570140;
	assert(reg == 0x30706070);
	return fault == BUSY;
}
static void writel(unsigned int v, unsigned long reg)
{
	assert(!active);
	writes++;
	if (reg == 0x345111c0) {
		assert((v & ~2U) == 0x20000);
		bus = v & 2;
	} else {
		assert(reg == 0x34511124 && (v & ~7U) == 0x70000);
		source = v & 7;
	}
}
#include "../tools/jr510_uboot/files/board/jlq/jr510/gauge_clock.h"
int main(void)
{
	for (fault = OK; fault <= ENABLE; fault++) {
		for (unsigned int i = 0; i < 16; i++) {
			writes = controller = 0;
			active = marked = waited = false;
			bus = (i >> 2) & 2;
			source = i & 7;
			assert(mind_gauge_fixup(&fault) == (fault == OK));
			assert(active == (fault == OK));
			assert(bus == (active ? 2 : (i >> 2) & 2));
			assert(source == (active ? 3 : i & 7));
			assert(writes == (active ? 2 : fault <= DISABLE ? 0 : 4));
		}
	}
	puts("160 loader handoffs passed");
}
