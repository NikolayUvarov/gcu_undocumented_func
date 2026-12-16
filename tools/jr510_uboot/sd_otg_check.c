/* SPDX-License-Identifier: GPL-2.0 */
/* Model the measured SD7601AD2, the frost PMIC, and a cable that can change during setup. */
#include <assert.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>

#define GPIO_IN 0x3450d084UL
#define GPIO_ID_BIT 29
static unsigned int pad, dir, input, delay, boosts, writes;
static int reg[16], rt, up, bad, fail, phy, disconnect, fault;
static int otg_pmic(int offset)
{
	switch (offset) {
	case 0xc404: case 0xc405: return 0x10;
	case 0xc440: return 0;
	case 0xc446: return 0x80;
	case 0xc410: return up;
	case 0x810: return rt;
	default: assert(0);
	}
}
static unsigned int readl(unsigned long a)
{
	switch (a) {
	case 0x345010d4UL: return pad;
	case 0x3450d04cUL: return dir;
	case GPIO_IN: return input;
	default: assert(0);
	}
}
static void writel(unsigned int v, unsigned long a)
{
	assert(a == 0x345010d4UL && (v & ~0x303U) == (pad & ~0x303U));
	pad = v;
}
static void mdelay(unsigned int ms)
{
	delay += ms;
	assert(delay < 500);
	if (disconnect && delay >= (unsigned)disconnect)
		input = 1U << 29;
}
static int chg_read(int r)
{
	assert(r >= 0 && r < 16);
	return r == bad ? -5 : reg[r];
}
static int i2c_setup(int address) { assert(address == 0x6b); return 0; }
static int chg_update(int r, int mask, int bits)
{
	assert((r == 1 && mask == 0x20) || (r == 2 && mask == 0x80) || (r == 6 && mask == 0x30));
	if ((int)++writes == fail)
		return -5;
	reg[r] = (reg[r] & ~mask) | (bits & mask);
	if (r == 1) {
		reg[8] = 0;
		if (reg[1] & 0x20) {
			assert(!input && !rt && phy == 1);
			assert((reg[2] & 0x80) && (reg[6] & 0x30) == 0x20);
			boosts++;
			reg[8] = 0xe0;
			reg[9] = fault;
		}
	}
	return 0;
}
static int usb_phy(bool host)
{
	if (phy < 0)
		return -1;
	phy = host ? 1 : 2;
	return 0;
}
static bool mind_usb_host_ready(void) { return phy == 1; }

#include "files/board/jlq/jr510/sd_otg.h"

static void reset(void)
{
	assert(!otg_changed);
	otg_armed = false;
	otg_held = 0;
	pad = 0x1200;
	dir = input = delay = boosts = writes = 0;
	rt = up = fail = phy = disconnect = fault = 0;
	bad = -1;
	memset(reg, 0, sizeof(reg));
	reg[1] = 0x1a;
	reg[2] = 0x21;
	reg[5] = 0x8f;
	reg[6] = 0xc6;
	reg[14] = 2;
	reg[15] = 0xa2;
}

static void select_host(void)
{
	reset();
	for (int i = 0; i < 4; i++)
		mind_otg_sample();
	assert(otg_armed);
	up = 1;
}

int main(void)
{
	reset();
	up = 1;
	rt = 4;
	reg[8] = 0x24;
	mind_otg_sample();
	assert(mind_otg_boot() == 0 && phy == 2 && !writes);
	reset();
	for (int i = 0; i < 8; i++) {
		up = i == 3 || i == 7 ? -5 : 0;
		mind_otg_sample();
	}
	assert(!otg_armed && mind_otg_boot() == 0 && !writes);
	select_host();
	assert(mind_otg_boot() == 1 && boosts == 1 && otg_changed && !otg_armed);
	assert(mind_otg_stop() && !otg_changed && reg[1] == 0x1a && reg[2] == 0x21 && reg[6] == 0xc6);
	assert(mind_otg_stop());
	reset();
	reg[1] |= 0x20;
	reg[8] = 0xe0;
	assert(mind_otg_boot() == 0 && phy == 2 && !(reg[1] & 0x20));
	for (int i = 0; i < 14; i++) {
		select_host();
		switch (i) {
		case 0: rt = 4; break;
		case 1: rt = -5; break;
		case 2: input = 1U << 29; break;
		case 3: dir = 1U << 13; break;
		case 4: pad = ~0U; break;
		case 5: reg[14] = 1; break;
		case 6: reg[15] = 0xa1; break;
		case 7: reg[8] = 4; break;
		case 8: reg[10] = 0x80; break;
		case 9: reg[9] = 0x40; break;
		case 10: reg[5] |= 0x10; break;
		case 11: disconnect = 50; break;
		case 12: phy = -1; break;
		case 13: reg[8] = 0xe0; break;
		}
		assert(mind_otg_boot() < 0 && !boosts && !writes);
	}
	const int errors[] = {1, 2, 5, 6, 8, 9, 10, 14, 15};
	for (unsigned i = 0; i < sizeof(errors) / sizeof(*errors); i++) {
		select_host();
		bad = errors[i];
		assert(mind_otg_boot() < 0 && !boosts);
	}
	for (int i = 1; i <= 3; i++) {
		select_host();
		fail = i;
		assert(mind_otg_boot() < 0 && !boosts && !otg_changed);
		assert(reg[1] == 0x1a && reg[2] == 0x21 && reg[6] == 0xc6);
	}
	select_host();
	fault = 0x40;
	assert(mind_otg_boot() < 0 && boosts == 1 && !(reg[1] & 0x20));
	select_host();
	disconnect = 100;
	assert(mind_otg_boot() < 0 && boosts == 1 && !(reg[1] & 0x20));
	select_host();
	assert(mind_otg_boot() == 1);
	bad = 14;
	assert(!mind_otg_stop() && otg_changed);
	bad = -1;
	assert(mind_otg_stop() && !(reg[1] & 0x20));
	puts("frost SD OTG power and role model passed");
}
