// SPDX-License-Identifier: GPL-2.0
/* 100005-MOB-0072. A PM6125, DesignWare I2C6 and a guard around the framebuffer. */
#include <assert.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>

struct udevice {
	int status, action, control, writes, fail, busy;
};

static int pmic_reg_read(struct udevice *d, int reg)
{
	switch (reg) {
	case 0x804: return 1;
	case 0x805: return 4;
	case 0x810: return d->busy && d->writes ? 4 : d->status;
	case 0x85a: return d->action;
	case 0x85b: return d->control;
	default: assert(false);
	}
}

static int pmic_reg_write(struct udevice *d, int reg, int value)
{
	if (reg == 0x85a) {
		assert(!d->control && (value == 1 || value == 4));
		d->action = value;
	} else {
		assert(reg == 0x85b && (value == 0 || value == 128));
		d->control = value;
	}
	return ++d->writes == d->fail ? -1 : 0;
}

static void udelay(unsigned int n) { assert(n <= 1000); }

#include "files/board/jlq/jr510/charge.h"
#include "files/board/jlq/jr510/meter.h"

static unsigned int source, gate, enable, pos, high, rx, word, mv, level, nack, stall;
static unsigned long base = 0x30706000;

static unsigned int readl(unsigned long addr)
{
	if (addr == 0x345111c0)
		return gate;
	if (addr == 0x34511124)
		return source;
	assert(gate == 2 && source == 3);
	switch (addr - base) {
	case 0xfc: return 0x44570140;
	case 0x70: return rx ? 8 : 0;
	case 0x9c: return enable;
	case 0x40: case 0x54: return 0;
	case 0x34: return nack ? 64 : 0;
	case 0x10:
		assert(rx);
		rx--;
		return (word >> (high++ * 8)) & 255;
	default: assert(false);
	}
}

static void writel(unsigned int v, unsigned long addr)
{
	if (addr == 0x345111c0) {
		assert((v & ~2u) == 0x20000);
		gate = v & 2;
		return;
	}
	if (addr == 0x34511124) {
		assert((v & ~7u) == 0x70000);
		source = v & 7;
		return;
	}
	assert(gate == 2 && source == 3);
	switch (addr - base) {
	case 0x6c: enable = v; rx = 0; break;
	case 0x04: assert(v == 0x55 && !enable); break;
	case 0: case 0x14: case 0x18: case 0x30: assert(!enable); break;
	case 0x10:
		assert(enable && !rx);
		switch (pos++ % 3) {
		case 0:
			assert(v == 4 || v == 0x1c);
			word = v == 4 ? mv : level;
			break;
		case 1: assert(v == 0x500); break;
		case 2: assert(v == 0x300); high = 0; rx = stall ? 0 : 2; break;
		}
		break;
	default: assert(false);
	}
}

#include "files/board/jlq/jr510/gauge.h"

static void test_reason(void)
{
	struct frost_start s = {0x40, 0, 2, 128};
	int i;

	assert(charge_start(s, 0));
	for (i = -1; i < 256; i++) {
		s.pon = i;
		assert(charge_start(s, 0) == (i == 64));
	}
	s.pon = 0xc0;
	s.poff = 128;
	assert(charge_start(s, 0));
	s.pon = 64;
	assert(charge_start(s, 0));
	assert(!charge_start(s, 3) && !charge_start(s, -1));
	s.warm = 1;
	assert(!charge_start(s, 0));
	s.warm = 0;
	s.sequence = 0x40;
	assert(!charge_start(s, 0));
}

static void test_keys(void)
{
	struct charge_state s = {0};

	assert(charge_step(&s, 10, 5) == STAY);
	assert(charge_step(&s, 3100, 5) == STAY);
	assert(charge_step(&s, 3200, 4) == STAY);
	assert(charge_step(&s, 3250, 4) == STAY);
	assert(charge_step(&s, 8000, 4) == BLANK);
	assert(charge_step(&s, 8100, 5) == SHOW);
	assert(charge_step(&s, 10099, 4) == STAY);
	assert(charge_step(&s, 10150, 4) == STAY);
	assert(charge_step(&s, 10200, 5) == SHOW);
	assert(charge_step(&s, 12500, -1) == STAY);
	assert(charge_step(&s, 12550, 4) == STAY);
	assert(charge_step(&s, 12600, 4) == STAY);
	assert(charge_step(&s, 13000, 5) == SHOW);
	assert(charge_step(&s, 13050, 4) == STAY);
	assert(charge_step(&s, 13100, 5) == STAY);
	assert(charge_step(&s, 15000, 4) == STAY);
	assert(charge_step(&s, 15050, 4) == BOOT);
	assert(charge_step(&s, 15100, 6) == RECOVER);
	s = (struct charge_state){0};
	assert(charge_step(&s, 50, 0) == STAY);
	assert(charge_step(&s, 450, 4) == STAY);
	assert(charge_step(&s, 550, 0) == STAY);
	assert(charge_step(&s, 950, 255) == STAY);
	assert(charge_step(&s, 1050, 0) == STAY);
	assert(charge_step(&s, 1649, 0) == STAY);
	assert(charge_step(&s, 1650, 0) == OFF);
	assert(charge_step(&s, 2100, 0) == STAY);
	assert(charge_step(&s, 2150, 4) == STAY);
	assert(charge_step(&s, 2200, 0) == STAY);
	assert(charge_step(&s, 2900, 0) == OFF);
}

static void test_off(void)
{
	struct udevice d;
	int i;

	for (i = 0; i <= 3; i++) {
		d = (struct udevice){ .control = 128, .action = 1, .fail = i };
		assert(charge_off(&d) == (i == 0));
		assert(d.action == (i ? 1 : 4) && d.control == 128);
	}
	d = (struct udevice){ .control = 128, .action = 1, .busy = 1 };
	assert(!charge_off(&d) && d.action == 1 && d.control == 128);
	for (i = -1; i <= 7; i++) {
		if (!i)
			continue;
		d = (struct udevice){ .control = 128, .action = 1, .status = i };
		assert(!charge_off(&d) && !d.writes);
	}
}

int main(int argc, char **argv)
{
	static unsigned int pixels[720 * 1650];
	int i;

	(void)argv;
	test_reason();
	test_keys();
	test_off();
	mv = 4000;
	for (i = 0; i < 102; i++) {
		level = i;
		assert(gauge_percent() == (i > 100 ? -1 : i));
		assert(!enable && !source && !gate && !rx);
		meter_paint(pixels, i, true);
		assert(!pixels[0] && !pixels[720 * 1650 - 1]);
		assert(pixels[676 * 720 + 288] == 0xff91dacb);
		if (i <= 100)
			assert(pixels[692 * 720 + 304] == (i == 100 ? 0xff23b99c : 0xff101821));
	}
	nack = 1;
	assert(gauge_percent() == -1 && !enable && !gate && !source);
	nack = 0;
	stall = 1;
	assert(gauge_percent() == -1 && !enable && !gate && !source);
	stall = 0;
	level = 50;
	mv = 0xffff;
	assert(gauge_percent() == -1 && !enable && !gate && !source);
	meter_paint(pixels, -1, false);
	assert(pixels[676 * 720 + 288] == 0xffabb3be);
	if (argc > 1) {
		meter_paint(pixels, 73, true);
		assert(fwrite(pixels, sizeof(pixels), 1, stdout) == 1);
	}
	return 0;
}
