/* SPDX-License-Identifier: GPL-2.0 */
/* Automatic USB role selection on the enrolled BOE handset (100005-MOB-0074). */
#ifndef FROST_SD_OTG_H
#define FROST_SD_OTG_H

#define OTG_PAD 0x345010d4UL
#define OTG_DIR 0x3450d04cUL
#define OTG_INPUT 0x3450d084UL

static bool otg_changed;
static int otg_current, otg_voltage;
static const char *otg_stage;
static int otg_failed_reg, otg_failed_value;

/* GPIO61 is pad 53, active low. An output, failed read or changed mux is not an adapter. */
static int otg_id(void)
{
	unsigned int pad = readl(OTG_PAD), dir = readl(OTG_DIR), input = readl(OTG_INPUT);

	if ((pad & 0x303) != 0x100 || (dir & (1U << 13)) || input == ~0U)
		return -1;
	return (input >> 29) & 1;
}

static int otg_detect(void)
{
	unsigned int pad = readl(OTG_PAD);
	int id, i;

	if (pad == ~0U || (readl(OTG_DIR) & (1U << 13)))
		return -1;
	writel((pad & ~0x303U) | 0x100, OTG_PAD);
	mdelay(20);
	id = otg_id();
	for (i = 0; id >= 0 && i < 5; i++) {
		mdelay(40);
		if (otg_id() != id)
			return -1;
	}
	return id;
}

static bool otg_chip(void)
{
	return !i2c_setup(0x6b) && chg_read(0x0e) == 2 && chg_read(0x0f) == 0xa2;
}

static bool otg_bits(int reg, int mask, int expected)
{
	int v = chg_read(reg);

	if (v >= 0 && (v & mask) == expected)
		return true;
	/* Record the first mismatch before cleanup or a second fault read. */
	if (!otg_failed_reg) {
		otg_failed_reg = reg;
		otg_failed_value = v;
	}
	return false;
}

/* Refuse CBLPWR, VBUS, an active charger or boost, watchdog and faults. */
static bool otg_idle(void)
{
	int rt = otg_pmic(0x810);

	return rt >= 0 && !(rt & 7) && otg_id() == 0 &&
	       otg_bits(1, 0x20, 0) && otg_bits(5, 0x30, 0) &&
	       otg_bits(8, 0xff, 0) && otg_bits(10, 0x80, 0) && otg_bits(9, 0xff, 0);
}

static bool otg_running(void)
{
	return otg_id() == 0 && mind_usb_host_ready() &&
	       otg_bits(1, 0x20, 0x20) && otg_bits(8, 0xe0, 0xe0) && otg_bits(9, 0xff, 0);
}

/* Keep ownership on a bus error so the recovery path can try again. */
bool mind_otg_stop(void)
{
	if (!otg_changed)
		return true;
	if (!otg_chip() || chg_update(1, 0x20, 0) || !otg_bits(1, 0x20, 0) ||
	    chg_update(2, 0x80, otg_current) || chg_update(6, 0x30, otg_voltage))
		return false;
	otg_changed = false;
	return true;
}

/* A warm reset can leave the boost on. Never enter the PC role with it enabled. */
static bool otg_disconnect(void)
{
	int status;

	if (otg_changed)
		return mind_otg_stop();
	if (!otg_chip())
		return false;
	if (otg_bits(1, 0x20, 0)) {
		status = chg_read(8);
		return status >= 0 && (status & 0xe0) != 0xe0;
	}
	if (!otg_bits(1, 0x20, 0x20) || chg_update(1, 0x20, 0))
		return false;
	mdelay(50);
	status = chg_read(8);
	return otg_bits(1, 0x20, 0) && status >= 0 && (status & 0xe0) != 0xe0;
}

static bool otg_start(void)
{
	otg_failed_reg = 0;
	otg_stage = "idle";
	if (otg_changed || !otg_chip() || !otg_idle())
		return false;
	mdelay(30);
	otg_stage = "PHY";
	if (!otg_idle() || usb_phy(true) || !mind_usb_host_ready())
		return false;
	otg_stage = "supply";
	otg_current = chg_read(2);
	otg_voltage = chg_read(6);
	if (otg_current < 0 || otg_voltage < 0 || !otg_idle())
		return false;
	otg_stage = "prepare";
	otg_changed = true;
	if (chg_update(2, 0x80, 0x80) || chg_update(6, 0x30, 0x20) ||
	    !otg_bits(2, 0x80, 0x80) || !otg_bits(6, 0x30, 0x20) ||
	    !otg_idle() || chg_update(1, 0x20, 0x20))
		return false;
	otg_stage = "boost";
	mdelay(50);
	return otg_running();
}

/* Keep the refusal visible on the panel after power has been verified off. */
static int otg_refused(const char *stage)
{
	int reg = otg_failed_reg, value = otg_failed_value;
	bool safe = mind_otg_stop();

	if (reg)
		printf("MIND SD: first SD7601 reg %x read %x\n", reg, value);

	printf("MIND SD: OTG refused at %s, off %d\n", stage, safe);
	printf("ID %d DIR %x PAD %x PON %d\n", otg_id(), readl(OTG_DIR), readl(OTG_PAD), otg_pmic(0x810));
	if (safe && otg_chip()) {
		printf("SD7601 01=%x 05=%x 08=%x 09=%x 0A=%x\n",
		       chg_read(1), chg_read(5), chg_read(8), chg_read(9), chg_read(10));
		mdelay(6000);
	}
	return -1;
}

/* Zero selects the normal gadget, one the host, a negative result a local boot only. */
int mind_otg_boot(void)
{
	int id;

	otg_failed_reg = 0;
	if (!otg_disconnect()) {
		printf("MIND SD: USB power state unknown, no handoff\n");
		return -1;
	}
	id = otg_detect();
	if (id < 0)
		return otg_refused("adapter");
	if (id == 1)
		return usb_phy(false) ? -1 : 0;
	if (!otg_start())
		return otg_refused(otg_stage);
	printf("MIND SD: OTG adapter, boost verified\n");
	return 1;
}
#endif
