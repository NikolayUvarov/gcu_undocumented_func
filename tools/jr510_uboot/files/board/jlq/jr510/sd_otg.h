/* SPDX-License-Identifier: GPL-2.0 */
/* One explicit host boot on the enrolled BOE handset (100005-MOB-0074). */
#ifndef FROST_SD_OTG_H
#define FROST_SD_OTG_H

#define OTG_PAD 0x345010d4UL
#define OTG_DIR 0x3450d04cUL
#define OTG_INPUT 0x3450d084UL

static bool otg_armed, otg_changed;
static unsigned int otg_held;
static int otg_current, otg_voltage;

/* PM6125 GPIO5 is Volume Up. Do not reconfigure the PMIC. */
static bool otg_requested(void)
{
	return otg_pmic(0xc404) == 0x10 && otg_pmic(0xc405) == 0x10 &&
	       otg_pmic(0xc440) == 0 && otg_pmic(0xc446) == 0x80 && otg_pmic(0xc410) == 0;
}

/* GPIO61 is pad 53, active low, pulled up. Never take an output away from another owner. */
static bool otg_adapter(void)
{
	unsigned int pad = readl(OTG_PAD);

	if (pad == ~0U || (readl(OTG_DIR) & (1U << 13)))
		return false;
	writel((pad & ~0x303U) | 0x100, OTG_PAD);
	mdelay(20);
	return (readl(OTG_PAD) & 0x303) == 0x100 && !(readl(OTG_INPUT) & (1U << 29));
}

static bool otg_chip(void)
{
	return !i2c_setup(0x6b) && chg_read(0x0e) == 2 && chg_read(0x0f) == 0xa2;
}

static bool otg_bits(int reg, int mask, int expected)
{
	int v = chg_read(reg);

	return v >= 0 && (v & mask) == expected;
}

/* Refuse CBLPWR, VBUS, an active charger or boost, watchdog and faults. */
static bool otg_idle(void)
{
	int rt = otg_pmic(0x810);

	return rt >= 0 && !(rt & 7) && !(readl(OTG_INPUT) & (1U << 29)) &&
	       otg_bits(1, 0x20, 0) && otg_bits(5, 0x30, 0) &&
	       otg_bits(8, 0xff, 0) && otg_bits(10, 0x80, 0) && chg_read(9) == 0;
}

static bool otg_running(void)
{
	return !(readl(OTG_INPUT) & (1U << 29)) && mind_usb_host_ready() &&
	       otg_bits(1, 0x20, 0x20) && otg_bits(8, 0xe0, 0xe0) && chg_read(9) == 0;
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
	if (!otg_armed || otg_changed)
		return false;
	otg_armed = false;
	if (!otg_adapter() || !otg_chip() || !otg_idle())
		return false;
	mdelay(30);
	if (!otg_idle() || usb_phy(true) || !mind_usb_host_ready())
		return false;
	otg_current = chg_read(2);
	otg_voltage = chg_read(6);
	if (otg_current < 0 || otg_voltage < 0 || !otg_idle())
		return false;
	otg_changed = true;
	if (chg_update(2, 0x80, 0x80) || chg_update(6, 0x30, 0x20) ||
	    !otg_bits(2, 0x80, 0x80) || !otg_bits(6, 0x30, 0x20) ||
	    !otg_idle() || chg_update(1, 0x20, 0x20))
		return false;
	mdelay(50);
	return otg_running();
}

void mind_otg_sample(void)
{
	otg_held = otg_requested() ? otg_held + 1 : 0;
	if (!otg_armed && otg_held == 4) {
		otg_armed = true;
		printf("MIND SD: OTG requested, release Volume Up\n");
	}
}

/* Zero selects the normal gadget, one the host, a negative result a local boot only. */
int mind_otg_boot(void)
{
	if (!otg_disconnect()) {
		printf("MIND SD: USB power state unknown, no handoff\n");
		return -1;
	}
	if (!otg_armed)
		return usb_phy(false) ? -1 : 0;
	if (otg_start())
		return 1;
	printf("MIND SD: OTG refused, ID %u, PMIC %d\n",
	       (readl(GPIO_IN) >> GPIO_ID_BIT) & 1, otg_pmic(0x810));
	if (!mind_otg_stop())
		printf("MIND SD: could not verify OTG power off\n");
	return -1;
}
#endif
