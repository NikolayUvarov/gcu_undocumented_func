/* SPDX-License-Identifier: GPL-2.0 */
/* Exercise the SD handoff with the actual compiled board tree. */
#include <assert.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>
#include <libfdt.h>
#include "files/board/jlq/jr510/sd_tree.h"
#include "files/board/jlq/jr510/sd_host_tree.h"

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
#ifdef CHECK_ACCEL
enum accel_fault {
	NONE, HUB, PCLK, CLK, SCL, SDA, TYPE, ENABLE, ABORT, TIMEOUT, EXTRA, WRONG_ID, DISABLE
};
static enum accel_fault fault;
static unsigned int pclk, clk, scl, sda, commands, enabled, transactions, delays;
static unsigned int accel_read(unsigned long reg)
{
	if (reg >= 0x3303c000 && reg < 0x3303c020)
		return fault == HUB && reg == 0x3303c01c;
	switch (reg) {
	case 0x3410300c: return fault == PCLK ? 0 : pclk;
	case 0x34511120: return fault == CLK ? 0 : clk;
	case 0x34501058: return fault == SCL ? 0 : scl;
	case 0x3450105c: return fault == SDA ? 0 : sda;
	case 0x341000fc: return fault == TYPE ? ~0U : 0x44570140;
	case 0x3410009c: return fault == ENABLE ? 0 : fault == DISABLE && commands ? 1 : enabled;
	case 0x34100040: return 0;
	case 0x34100034: return fault == ABORT ? 0x40 : 0;
	case 0x34100070: return fault == TIMEOUT ? 0 : 0xe;
	case 0x34100078: return fault == EXTRA ? 2 : 1;
	case 0x34100010: assert(commands == 2); return fault == WRONG_ID ? 0xff : 0x11;
	default: assert(0); return 0;
	}
}
static void accel_write(unsigned long reg, unsigned int value)
{
	transactions++;
	switch (reg) {
	case 0x3410300c: assert(value == (pclk | 0x60) || fault == PCLK); pclk = value; break;
	case 0x34511120: assert(value == 0x70005); clk = value; break;
	case 0x34501058: assert(value == 0x1100 || fault == SCL); scl = value; break;
	case 0x3450105c: assert(value == 0x1100 || fault == SDA); sda = value; break;
	case 0x3410006c: enabled = value; break;
	case 0x34100000: assert(value == 0x65); break;
	case 0x3410001c: assert(value == 43); break;
	case 0x34100020: assert(value == 111); break;
	case 0x3410007c: assert(value == 21); break;
	case 0x34100038: case 0x3410003c: case 0x34100030: assert(!value); break;
	case 0x34100004: assert(value == 0x18); break;
	case 0x34100010:
		assert(enabled && commands < 2 && value == (commands ? 0x300 : 0x0f));
		commands++;
		break;
	default: assert(0);
	}
}
static void accel_delay(unsigned int us)
{
	delays += us;
	assert(delays <= 150010);
}
#include "files/board/jlq/jr510/accel_tree.h"

static void reset_accel(void)
{
	pclk = 0x2fc9d;
	clk = enabled = commands = transactions = delays = 0;
	scl = sda = 0x1200;
}

static void check_accel(void)
{
	int n = fdt_path_offset(tree, "/i2c@34100000");
	const char *bad[] = { "clock-frequency", "status", "compatible", "reg", "interrupts", "interrupts-extended" };
	unsigned int i;

	assert(n >= 0 && !accel_tree(tree, 0) && !accel_tree(tree, 79999999) && !transactions);
	for (i = 0; i < sizeof(bad) / sizeof(*bad); i++) {
		assert(!fdt_setprop_u32(tree, n, bad[i], 0));
		assert(accel_tree(tree, 80000000) < 0 && !transactions);
		restore();
	}
	for (fault = HUB; fault <= DISABLE; fault++) {
		reset_accel();
		assert(!accel_tree(tree, 80000000) && !enabled);
		assert(!strcmp(fdt_getprop(tree, n, "status", NULL), "disabled"));
		if (fault == HUB)
			assert(!transactions);
	}
	fault = NONE;
	reset_accel();
}
#endif
#ifdef CHECK_DSI
static unsigned int reads, writes, stuck_at, stuck_status, command_mode;

static unsigned int panel_read(unsigned int reg)
{
	reads++;
	if (reg == 0x68)
		return command_mode;
	assert(reg == 0x74);
	return writes == stuck_at ? stuck_status : 0x00050015;
}

static void panel_write(unsigned int reg, unsigned int value)
{
	const unsigned int data[] = { 0x10ff, 0x229, 0x01fb, 0x229, 0x0451, 0x339 };

	assert(writes < 6 && reg == (writes % 2 ? 0x6c : 0x70));
	assert(value == data[writes++]);
}
#include "files/board/jlq/jr510/panel_light.h"

static void check_panel(void)
{
	int n = fdt_path_offset(tree, "/dsi@30620000");
	unsigned int i;

	assert(n >= 0);
	assert(!panel_tree(tree, 0) && !panel_tree(tree, 79999999) && !reads);
	assert(!panel_tree(tree, 80000000) && reads == 1 && !writes);
	command_mode = 0x010f7f00;
	assert(!panel_tree(tree, 80000000) && !writes);
	stuck_status = ~0U;
	assert(!panel_tree(tree, 80000000) && !writes);
	for (i = 0; i <= 6; i++) {
		writes = reads = 0;
		stuck_at = i;
		stuck_status = i % 2 ? 8 : 2;
		assert(!panel_tree(tree, 80000000) && writes == i);
		assert(reads == 100001 + i);
		assert(!strcmp(fdt_getprop(tree, n, "status", NULL), "disabled"));
	}
	stuck_at = 7;
	reads = writes = 0;
	assert(!fdt_setprop_u32(tree, n, "reg", 0x30620000));
	assert(panel_tree(tree, 80000000) < 0);
	restore();
	assert(!fdt_setprop_string(tree, n, "status", "okay"));
	assert(panel_tree(tree, 80000000) < 0);
	restore();
	assert(!fdt_setprop_string(tree, n, "compatible", "unknown"));
	assert(panel_tree(tree, 80000000) < 0);
	restore();
	assert(!fdt_del_node(tree, n));
	assert(panel_tree(tree, 80000000) < 0 && !reads && !writes);
	restore();
}
#endif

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
	assert(!fdt_setprop_u32(tree, n, "reg", 0x30740000));
	assert(sd_host_tree(tree) < 0);
	restore();
	assert(!fdt_setprop_string(tree, n, "status", "okay"));
	assert(sd_host_tree(tree) < 0);
	restore();
	assert(!fdt_setprop_string(tree, n, "compatible", "other"));
	assert(sd_host_tree(tree) < 0);
	restore();
	assert(!fdt_setprop_string(tree, n, "mind,usb-gadget", "id0"));
	assert(sd_host_tree(tree) < 0);
	restore();
	assert(!fdt_setprop_empty(tree, n, "mind,usb-host"));
	assert(sd_host_tree(tree) < 0);
	assert(sd_tree(tree, 0, true, "id0") < 0);
	restore();
	assert(sd_tree(tree, 0, true, "") == 0);
	assert(sd_tree(tree, 0, true, "id0") < 0);
	restore();
#ifdef CHECK_PAIRED
#ifdef CHECK_ACCEL
	check_accel();
#endif
#ifdef CHECK_DSI
	check_panel();
#endif
	paired_radio(!strcmp(argv[2], "wcn"));
#endif
	if (!strcmp(argv[1], "usb"))
		assert(sd_tree(tree, 1797344000, true, "id0") == 1);
	else
		assert(sd_tree(tree, 0, false, "id0") == 0);
	if (!strcmp(argv[1], "host")) {
		assert(sd_host_tree(tree) == 0);
		assert(sd_host_tree(tree) < 0);
	}
#ifdef CHECK_PAIRED
	paired_touch(!strcmp(argv[3], "touch"));
#ifdef CHECK_DSI
	bool enabled = !strcmp(argv[3], "touch");
	assert(!panel_tree(tree, enabled ? 80000000 : 0));
	assert(writes == (enabled ? 6u : 0u));
	n = fdt_path_offset(tree, "/dsi@30620000");
	assert(n >= 0 && !strcmp(fdt_getprop(tree, n, "status", NULL), enabled ? "okay" : "disabled"));
#ifdef CHECK_ACCEL
	assert(!accel_tree(tree, enabled ? 80000000 : 0));
	assert(!enabled || (commands == 2 && !accel_read(0x3410009c)));
	n = fdt_path_offset(tree, "/i2c@34100000");
	assert(n >= 0 && !strcmp(fdt_getprop(tree, n, "status", NULL), enabled ? "okay" : "disabled"));
#endif
#endif
	assert(!fdt_pack(tree));
#endif
	assert(fwrite(tree, 1, fdt_totalsize(tree), stdout) == fdt_totalsize(tree));
	return 0;
}
