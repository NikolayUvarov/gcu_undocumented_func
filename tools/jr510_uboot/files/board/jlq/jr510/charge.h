/* SPDX-License-Identifier: GPL-2.0 */
/* The paired BOE phone before the card, radio and USB handoffs (100005-MOB-0072). */
#ifndef FROST_CHARGE_H
#define FROST_CHARGE_H

struct frost_start {
	int pon, warm, poff, sequence;
};

/* 41 is the observed update restart. C0 alone cannot distinguish a deliberate Power press. */
static bool charge_start(struct frost_start s, int reason)
{
	if (reason != 0 || s.warm != 0 || s.sequence != 0x80)
		return false;
	return (s.pon == 0x40 && (s.poff == 2 || s.poff == 0x80)) ||
	       (s.pon == 0xc0 && s.poff == 0x80);
}

enum charge_action { STAY, SHOW, BLANK, BOOT, RECOVER, OFF };

struct charge_state {
	unsigned long lit_at, pressed_at, released_at, absent_at;
	unsigned int ups;
	bool dark, armed, down, absent, refused;
};

/* 0810 on this board: Power, Volume Down, CBLPWR. A held shutdown key cannot start MIND. */
static enum charge_action charge_step(struct charge_state *s, unsigned long now, int rt)
{
	if (rt < 0 || rt >= 255) {
		s->armed = s->down = s->absent = false;
		s->ups = 0;
	} else if (rt & 2) {
		return RECOVER;
	} else if (rt & 1) {
		s->absent = false;
		s->ups = 0;
		if (s->armed && !s->down) {
			s->pressed_at = now;
			s->down = true;
			s->lit_at = now;
			s->dark = false;
			return SHOW;
		}
	} else {
		if (!s->ups)
			s->released_at = now;
		if (s->ups < 2)
			s->ups++;
		if (s->ups == 2) {
			s->armed = true;
			if (s->down && s->released_at - s->pressed_at >= 2000)
				return BOOT;
			s->down = false;
		}
		if (rt & 4) {
			s->absent = s->refused = false;
		} else if (!s->absent) {
			s->absent_at = now;
			s->absent = true;
		} else if (!s->refused && now - s->absent_at >= 600) {
			s->refused = true;
			return OFF;
		}
	}
	if (!s->dark && now - s->lit_at >= 8000) {
		s->dark = true;
		return BLANK;
	}
	return STAY;
}

/* PM6125 Gen2 PS_HOLD. Keep the action enabled and leave the recovery keys alone. */
static bool hold_write(struct udevice *pmic, int reg, int value)
{
	return !pmic_reg_write(pmic, reg, value) && pmic_reg_read(pmic, reg) == value;
}

static bool charge_released(struct udevice *pmic)
{
	int rt = pmic_reg_read(pmic, 0x810);

	return rt >= 0 && rt < 255 && !(rt & 7);
}

static bool charge_off(struct udevice *pmic)
{
	int ctrl, action;

	if (pmic_reg_read(pmic, 0x804) != 1 || pmic_reg_read(pmic, 0x805) != 4)
		return false;
	ctrl = pmic_reg_read(pmic, 0x85b);
	action = pmic_reg_read(pmic, 0x85a);
	if (ctrl != 0x80 || (action != 1 && action != 4) || !charge_released(pmic))
		return false;
	if (action == 4)
		return true;
	if (hold_write(pmic, 0x85b, 0)) {
		udelay(1000);
		if (hold_write(pmic, 0x85a, 4) && hold_write(pmic, 0x85b, ctrl) &&
		    pmic_reg_read(pmic, 0x85a) == 4 && charge_released(pmic))
			return true;
	}
	if (hold_write(pmic, 0x85b, 0)) {
		udelay(1000);
		hold_write(pmic, 0x85a, action);
	}
	if (!hold_write(pmic, 0x85b, ctrl))
		hold_write(pmic, 0x85b, ctrl);
	return false;
}
#endif
