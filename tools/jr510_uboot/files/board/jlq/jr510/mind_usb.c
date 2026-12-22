// SPDX-License-Identifier: GPL-2.0
/*
 * MIND Core: the POCO C40's USB in U-Boot (100005-MOB-0029). The JR510 has one Synopsys DWC2 (HS OTG) at
 * 0x30740000 behind JLQ's UTMI PHY. The steps follow the stock kernel's phy-jlq-dwc2.c and the frost tree (Xiaomi's
 * frost-r-oss, GPL-2.0; register offsets and order only, no code):
 *  - the PHY's supplies (PM6125 L15 3.3 V on slave 1; L3 and L12 are always on), its control and parameter words,
 *    the USB resets in top_crg (each bit with a write enable 16 above) and the AHB clock's gate;
 *  - host: the PHY's VBUS-valid override off, the 5 V boost of the charger (SD7601 at I2C4 0x6b, or SGM4154x at 0x3b)
 *    on through the DesignWare I2C4, then U-Boot's dwc2 host driver with ForceHstMode;
 *  - gadget: VBUS-valid forced on, the core off the bus (soft disconnect), then U-Boot's dwc2 gadget driver for its
 *    fastboot, or MIND's own device driver on the PC's cable, the link's line (100005-DRV-0152).
 * The controller's node is disabled in the tree; `mind_usb bind host|gadget` binds it to one driver or the other.
 *
 * The core is single-point (GHWCFG2 bit 5): no split transactions, so a high-speed hub's full- and low-speed devices are
 * out of reach unless the port runs at full speed. `mind_dwc2_knobs` sets what a variant run asks for (100005-MOB-0044):
 * the UTMI+ width, the timeout calibration and HFIR the stock kernel's host sets, and full speed only.
 */

#include <command.h>
#include <env.h>
#include <cyclic.h>
#include <dm.h>
#include <g_dnl.h>
#include <time.h>
#include <asm/io.h>
#include <dm/lists.h>
#include <dm/root.h>
#include <dm/device-internal.h>
#include <dm/uclass-internal.h>
#include <linux/delay.h>
#include <power/pmic.h>

#define DWC2_BASE		0x30740000UL
#define DWC2_GOTGCTL		0x000
#define DWC2_GUSBCFG		0x00C
#define DWC2_GRSTCTL		0x010
#define DWC2_GINTSTS		0x014
#define DWC2_GSNPSID		0x040
#define DWC2_GHWCFG2		0x048
#define DWC2_GHWCFG3		0x04C
#define DWC2_GHWCFG4		0x050
#define DWC2_HCFG		0x400
#define DWC2_HFIR		0x404
#define DWC2_HPRT0		0x440
/* GUSBCFG: TOutCal, the 16-bit UTMI+ select, ULPI, the FS serial PHY; HCFG: FS/LS only; HFIR: reload control. */
#define USBCFG_TOUTCAL		0x7
#define USBCFG_PHYIF16		BIT(3)
#define USBCFG_ULPI		BIT(4)
#define USBCFG_PHYSEL		BIT(6)
#define HCFG_FSLS_ONLY		BIT(2)
#define HFIR_RLDCTRL		BIT(16)
#define HPRT0_ENA		BIT(2)
#define DWC2_DCTL		0x804
#define DCTL_SFTDISCON		BIT(1)
/* The PHY: control at +0 (bit4 NON_DRIV, bit3 SUSPENDM_DIS, bit1 VBUSVLDEXT, bit0 VBUSVLDEXTSEL), parameters at +4. */
#define PHY_CTL			0x3450E2E0UL
#define PHY_PARAM		0x3450E2E4UL
#define PHY_NON_DRIV		BIT(4)
#define PHY_SUSPENDM_DIS	BIT(3)
#define PHY_VBUSVLDEXT		BIT(1)
#define PHY_VBUSVLDEXTSEL	BIT(0)
/* The eye diagram of the C3QP boards (jr510_c3qp_common.dtsi). */
#define PHY_EYE			0x03FF66C6
/* top_crg: USB resets (bit2 POR asserted at 1, bit1 hrstn, bit0 prstn released at 1), the AHB clock gate (bit2). */
#define USB_RST			0x34511200UL
#define CG_CTL3			0x345111C8UL
#define CG_CTL3_USB_HCLK	0x00040004
/* PM6125 L15 on slave 1: millivolts at +0x40/+0x41, enable bit 7 at +0x46. */
#define L15			0x4E00
#define LDO_EN			BIT(7)
/* GPIO61, the ID pin (low: an OTG adapter), in the AP GPIO block. */
#define GPIO_IN			0x3450D084UL
#define GPIO_ID_BIT		29
/* I2C4 (DesignWare), its pins, its bus clock gate and its 19.2 MHz core clock. */
#define I2C4_BASE		0x34503000UL
#define I2C4_PCLK		0x345111C0UL
#define I2C4_PCLK_ON		0x04000400
#define I2C4_ICCLK		0x3451111CUL
#define I2C4_ICCLK_19M2		0x00070003
#define I2C4_PAD_SCL		0x34501050UL
#define I2C4_PAD_SDA		0x34501054UL
#define IC_CON			0x00
#define IC_TAR			0x04
#define IC_DATA_CMD		0x10
#define IC_SS_SCL_HCNT		0x14
#define IC_SS_SCL_LCNT		0x18
#define IC_RAW_INTR_STAT	0x34
#define IC_CLR_TX_ABRT		0x54
#define IC_ENABLE		0x6C
#define IC_STATUS		0x70
#define IC_TX_ABRT_SOURCE	0x80
#define IC_ENABLE_STATUS	0x9C
#define IC_COMP_TYPE		0xFC
#define IC_CMD_READ		BIT(8)
#define IC_CMD_STOP		BIT(9)
#define IC_STATUS_TFE		BIT(2)
#define IC_STATUS_RFNE		BIT(3)
#define IC_STATUS_MST_ACT	BIT(5)
#define IC_INTR_TX_ABRT		BIT(6)
/* The chargers on I2C4 and their OTG controls: R01 bit5 OTG, R02 bit7 1.2 A, R06[5:4] boost voltage, R08/R09 status. */
#define SD7601_ADDR		0x6b
#define SGM4154X_ADDR		0x3b

static struct udevice *pmic_slave(const char *name)
{
	struct udevice *pmic;

	return uclass_get_device_by_name(UCLASS_PMIC, name, &pmic) ? NULL : pmic;
}

/* The block's clock and resets, and the controller's registers only when both are on: a read before would hang. */
static void usb_info(void)
{
	u32 cg = readl(CG_CTL3), rst = readl(USB_RST);
	struct udevice *pmic = pmic_slave("pmic@1");
	bool live = (cg & BIT(2)) && (rst & 0x3) == 0x3;

	printf("USB: CG_CTL3 %08x, USB_RST %08x, PHY ctl %08x param %08x, ID (GPIO61) %u\n", cg, rst, readl(PHY_CTL),
	       readl(PHY_PARAM), (readl(GPIO_IN) >> GPIO_ID_BIT) & 1);
	if (pmic)
		printf("USB: L15 %d mV en %02x; L3 %d mV; L12 %d mV\n",
		       pmic_reg_read(pmic, L15 + 0x41) << 8 | pmic_reg_read(pmic, L15 + 0x40),
		       pmic_reg_read(pmic, L15 + 0x46), pmic_reg_read(pmic, 0x4241) << 8 | pmic_reg_read(pmic, 0x4240),
		       pmic_reg_read(pmic, 0x4B41) << 8 | pmic_reg_read(pmic, 0x4B40));
	if (!live) {
		printf("USB: the controller's clock or reset is off: its registers are not read\n");
		return;
	}
	printf("USB: GSNPSID %08x GHWCFG2 %08x GHWCFG3 %08x GHWCFG4 %08x GUSBCFG %08x GOTGCTL %08x GINTSTS %08x HPRT0 %08x\n",
	       readl(DWC2_BASE + DWC2_GSNPSID), readl(DWC2_BASE + DWC2_GHWCFG2), readl(DWC2_BASE + DWC2_GHWCFG3),
	       readl(DWC2_BASE + DWC2_GHWCFG4),
	       readl(DWC2_BASE + DWC2_GUSBCFG), readl(DWC2_BASE + DWC2_GOTGCTL), readl(DWC2_BASE + DWC2_GINTSTS),
	       readl(DWC2_BASE + DWC2_HPRT0));
}

/*
 * Whether the controller is set up for the host role, as `mind_usb phy host` leaves it: its clock and resets on, the
 * PHY's VBUS-valid override selected and off. jr510.c then marks its node `mind,usb-host` in the OS's tree, and only
 * then does MIND's init lend it (100005-MOB-0040, for DRV's 100005-DRV-0151): a gated core's read may hang.
 */
bool mind_usb_host_ready(void)
{
	return (readl(CG_CTL3) & BIT(2)) && (readl(USB_RST) & 0x3) == 0x3 &&
	       (readl(PHY_CTL) & (PHY_VBUSVLDEXTSEL | PHY_VBUSVLDEXT)) == PHY_VBUSVLDEXTSEL;
}

/*
 * Whether the controller is set up for the device role, as `mind_usb phy gadget` leaves it: its clock and resets on,
 * the PHY's VBUS-valid override selected and on. jr510.c then marks its node `mind,usb-gadget` with the serial number,
 * and MIND's init lends it to usb_serial, the link's line on the PC's cable (100005-DRV-0152).
 */
bool mind_usb_gadget_ready(void)
{
	return (readl(CG_CTL3) & BIT(2)) && (readl(USB_RST) & 0x3) == 0x3 &&
	       (readl(PHY_CTL) & (PHY_VBUSVLDEXTSEL | PHY_VBUSVLDEXT)) == (PHY_VBUSVLDEXTSEL | PHY_VBUSVLDEXT);
}

/* The PHY powered and out of reset, as jlq_dwc2_otg_phy_init does; then the role's VBUS-valid override. */
static int usb_phy(bool host)
{
	struct udevice *pmic = pmic_slave("pmic@1");
	u32 v;

	printf("USB: the PHY's words before: ctl %08x param %08x\n", readl(PHY_CTL), readl(PHY_PARAM));
	if (!pmic) {
		printf("USB: no PMIC slave 1: the PHY's 3.3 V is not set\n");
		return -ENODEV;
	}
	if (!(pmic_reg_read(pmic, L15 + 0x46) & LDO_EN)) {
		pmic_reg_write(pmic, L15 + 0x40, 3300 & 0xff);
		pmic_reg_write(pmic, L15 + 0x41, 3300 >> 8);
		pmic_reg_write(pmic, L15 + 0x46, LDO_EN);
		mdelay(5);
	}
	setbits_le32(PHY_CTL, PHY_SUSPENDM_DIS);
	setbits_le32(PHY_CTL, PHY_VBUSVLDEXTSEL);
	writel(0x00070004, USB_RST);		/* POR asserted, hrstn and prstn held */
	udelay(10);
	writel(PHY_EYE, PHY_PARAM);
	writel(0x00040000, USB_RST);		/* POR released */
	udelay(45);
	v = readl(CG_CTL3);
	writel(v | CG_CTL3_USB_HCLK, CG_CTL3);
	writel(0x00010001, USB_RST);		/* prstn released */
	writel(0x00020002, USB_RST);		/* hrstn released */
	udelay(10);
	v = readl(PHY_CTL) & ~PHY_NON_DRIV;
	v = host ? v & ~PHY_VBUSVLDEXT : v | PHY_VBUSVLDEXT;
	writel(v | PHY_SUSPENDM_DIS | PHY_VBUSVLDEXTSEL, PHY_CTL);
	/* The core just out of reset may pull D+ up: off the bus until a driver can answer the PC. */
	if (!host)
		setbits_le32(DWC2_BASE + DWC2_DCTL, DCTL_SFTDISCON);
	printf("USB: the PHY is up for the %s role\n", host ? "host" : "device");
	usb_info();
	return 0;
}

static void i2c_w(ulong reg, u32 v) { writel(v, I2C4_BASE + reg); }
static u32 i2c_r(ulong reg) { return readl(I2C4_BASE + reg); }

/* Waits for the status bit to be `on`; false on a timeout or an abort (a NACK). */
static bool i2c_wait(u32 bit, bool on)
{
	ulong start = get_timer(0);

	while (get_timer(start) < 20) {
		if (i2c_r(IC_RAW_INTR_STAT) & IC_INTR_TX_ABRT) {
			i2c_r(IC_CLR_TX_ABRT);
			return false;
		}
		if (!!(i2c_r(IC_STATUS) & bit) == on)
			return true;
	}
	return false;
}

/* I2C4 as a 100 kHz master to `addr`, from its 19.2 MHz clock. */
static int i2c_setup(u8 addr)
{
	ulong start = get_timer(0);

	writel(readl(I2C4_PCLK) | I2C4_PCLK_ON, I2C4_PCLK);
	writel(I2C4_ICCLK_19M2, I2C4_ICCLK);
	udelay(10);
	if ((i2c_r(IC_COMP_TYPE) & 0xffff0000) != 0x44570000) {
		printf("USB: I2C4 is not a DesignWare I2C (%08x)\n", i2c_r(IC_COMP_TYPE));
		return -ENODEV;
	}
	i2c_w(IC_ENABLE, 0);
	while ((i2c_r(IC_ENABLE_STATUS) & 1) && get_timer(start) < 20)
		;
	i2c_w(IC_CON, 0x63);			/* master, standard speed, restart, slave off */
	i2c_w(IC_SS_SCL_HCNT, 0x60);
	i2c_w(IC_SS_SCL_LCNT, 0x70);
	i2c_w(IC_TAR, addr);
	i2c_w(IC_ENABLE, 1);
	return 0;
}

static int chg_read(u8 reg)
{
	i2c_w(IC_DATA_CMD, reg);
	i2c_w(IC_DATA_CMD, IC_CMD_READ | IC_CMD_STOP);
	if (!i2c_wait(IC_STATUS_RFNE, true))
		return -EIO;
	return i2c_r(IC_DATA_CMD) & 0xff;
}

static int chg_write(u8 reg, u8 v)
{
	i2c_w(IC_DATA_CMD, reg);
	i2c_w(IC_DATA_CMD, v | IC_CMD_STOP);
	if (!i2c_wait(IC_STATUS_TFE, true) || !i2c_wait(IC_STATUS_MST_ACT, false))
		return -EIO;
	return 0;
}

/* Read-modify-write of one charger register; only the bits in `mask` change. */
static int chg_update(u8 reg, u8 mask, u8 v)
{
	int old = chg_read(reg);

	if (old < 0)
		return old;
	return chg_write(reg, (old & ~mask) | (v & mask));
}

/* I2C4 set up for the charger that answers (SD7601 at 0x6b, or SGM4154x at 0x3b); its address, or -ENODEV. */
static int chg_find(void)
{
	static const u8 addrs[] = { SD7601_ADDR, SGM4154X_ADDR };
	int i;

	for (i = 0; i < ARRAY_SIZE(addrs); i++) {
		if (i2c_setup(addrs[i]))
			return -ENODEV;
		if (chg_read(0x01) >= 0)
			return addrs[i];
	}
	printf("USB: no charger answers at 0x6b or 0x3b\n");
	return -ENODEV;
}

/*
 * The charger's state, read only: R01 (bit 5 OTG), R05 (bits 5:4 the watchdog, 00 off), R08 (bits 7:5 VBUS_STAT, 7 the
 * boost), R09 (bit 7 the watchdog's fault, bit 6 the boost's: VBUS overloaded or the battery too low).
 */
static int usb_chg(void)
{
	int addr = chg_find(), r8, r9;

	if (addr < 0)
		return addr;
	r8 = chg_read(0x08);
	r9 = chg_read(0x09);
	printf("USB: charger %02x: R01 %02x R05 %02x R08 %02x R09 %02x: boost %s, watchdog %s, boost fault %d, watchdog fault %d\n",
	       addr, chg_read(0x01), chg_read(0x05), r8, r9, r8 >= 0 && (r8 >> 5) == 7 ? "running" : "not running",
	       (chg_read(0x05) & 0x30) ? "on" : "off", r9 >= 0 && (r9 & BIT(6)) ? 1 : 0, r9 >= 0 && (r9 & BIT(7)) ? 1 : 0);
	return 0;
}

/* The charger's 5 V boost for an OTG device: 5.15 V, 1.2 A; nothing else of the charger changes. */
static int usb_vbus(bool on)
{
	int addr, r1, ret;

	printf("USB: I2C4 pads %08x %08x\n", readl(I2C4_PAD_SCL), readl(I2C4_PAD_SDA));
	addr = chg_find();
	if (addr < 0)
		return addr;
	r1 = chg_read(0x01);
	printf("USB: charger at %02x: R01 %02x R02 %02x R05 %02x R06 %02x R08 %02x R09 %02x R0B %02x R0E %02x R0F %02x\n",
	       addr, r1, chg_read(0x02), chg_read(0x05), chg_read(0x06), chg_read(0x08), chg_read(0x09),
	       chg_read(0x0B), chg_read(0x0E), chg_read(0x0F));
	if (on) {
		ret = chg_update(0x02, 0x80, 0x80);
		ret = ret ?: chg_update(0x06, 0x30, 0x20);
		ret = ret ?: chg_update(0x01, 0x60, 0x60);	/* OTG on, and the charger's watchdog kicked */
	} else {
		ret = chg_update(0x01, 0x20, 0x00);
	}
	mdelay(50);
	printf("USB: boost %s: %d; R01 %02x R08 %02x R09 %02x\n", on ? "on" : "off", ret, chg_read(0x01), chg_read(0x08),
	       chg_read(0x09));
	return ret;
}

#ifdef CONFIG_MIND_SD_WCN_ACCEL
static int otg_pmic(int reg)
{
	struct udevice *pmic = pmic_slave("pmic@0");

	return pmic ? pmic_reg_read(pmic, reg) : -ENODEV;
}

#include "sd_otg.h"
#endif

/* Binds the controller's node to the host or the gadget driver; both match "snps,dwc2", so it stays disabled. */
static int usb_bind(bool host)
{
	ofnode node = ofnode_path("/usb@30740000");
	struct udevice *dev;
	int ret;

	if (!ofnode_valid(node))
		return -ENOENT;
	if (!device_find_global_by_ofnode(node, &dev)) {
		printf("USB: already bound to %s\n", dev->driver->name);
		return 0;
	}
	ret = device_bind_driver_to_node(dm_root(), host ? "dwc2_usb" : "dwc2-udc-otg", "usb@30740000", node, &dev);
	printf("USB: bound to the %s driver: %d\n", host ? "host" : "gadget", ret);
	return ret;
}

/* The core's soft reset, as U-Boot's dwc2_core_reset: the AHB master idle, the reset's end, idle again; host mode back. */
static void dwc2_reset(void)
{
	ulong start = get_timer(0);

	while (!(readl(DWC2_BASE + DWC2_GRSTCTL) & BIT(31)) && get_timer(start) < 100)
		;
	writel(BIT(0), DWC2_BASE + DWC2_GRSTCTL);
	while ((readl(DWC2_BASE + DWC2_GRSTCTL) & BIT(0)) && get_timer(start) < 200)
		;
	while (!(readl(DWC2_BASE + DWC2_GRSTCTL) & BIT(31)) && get_timer(start) < 300)
		;
	while (!(readl(DWC2_BASE + DWC2_GINTSTS) & 1) && get_timer(start) < 450)
		;
}

/*
 * A variant run's settings (100005-MOB-0044), from the environment, each 0 when unset: mind_dwc2_w16 (16-bit UTMI+,
 * the stock kernel's width), mind_dwc2_tout (TOutCal, 7 the stock kernel's), mind_dwc2_fs (full and low speed only),
 * mind_dwc2_hfir (HFIR's reload control and its interval at each port enable, as the stock kernel writes them).
 * Stage 0 is after U-Boot's core set-up, 1 after its host set-up, 2 after each root port reset.
 */
void mind_dwc2_knobs(void *regs, int stage)
{
	ulong base = (ulong)regs, start;
	u32 usbcfg = readl(base + DWC2_GUSBCFG), v, mhz, frame;

	if (base != DWC2_BASE)
		return;
	switch (stage) {
	case 0:
		v = env_get_yesno("mind_dwc2_w16") == 1 ? usbcfg | USBCFG_PHYIF16 : usbcfg & ~USBCFG_PHYIF16;
		if (v != usbcfg) {
			writel(v, base + DWC2_GUSBCFG);
			dwc2_reset();
			writel(v, base + DWC2_GUSBCFG);
		}
		break;
	case 1:
		v = (usbcfg & ~USBCFG_TOUTCAL) | (env_get_ulong("mind_dwc2_tout", 10, 0) & USBCFG_TOUTCAL);
		writel(v, base + DWC2_GUSBCFG);
		if (env_get_yesno("mind_dwc2_fs") == 1)
			setbits_le32(base + DWC2_HCFG, HCFG_FSLS_ONLY);
		else
			clrbits_le32(base + DWC2_HCFG, HCFG_FSLS_ONLY);
		if (env_get_yesno("mind_dwc2_hfir") == 1)
			setbits_le32(base + DWC2_HFIR, HFIR_RLDCTRL);
		printf("MIND: dwc2 GUSBCFG %08x HCFG %08x HFIR %08x\n", readl(base + DWC2_GUSBCFG), readl(base + DWC2_HCFG),
		       readl(base + DWC2_HFIR));
		break;
	case 2:
		start = get_timer(0);
		while (!(readl(base + DWC2_HPRT0) & HPRT0_ENA) && get_timer(start) < 100)
			;
		if (env_get_yesno("mind_dwc2_hfir") == 1 && (readl(base + DWC2_HPRT0) & HPRT0_ENA)) {
			mhz = usbcfg & USBCFG_PHYSEL ? 48 : !(usbcfg & USBCFG_ULPI) && (usbcfg & USBCFG_PHYIF16) ? 30 : 60;
			frame = ((readl(base + DWC2_HPRT0) >> 17) & 3) == 0 ? 125 * mhz - 1 : 1000 * mhz - 1;
			writel((readl(base + DWC2_HFIR) & ~0xffff) | frame, base + DWC2_HFIR);
		}
		printf("MIND: dwc2 port reset: HPRT0 %08x HFIR %08x\n", readl(base + DWC2_HPRT0), readl(base + DWC2_HFIR));
		break;
	}
}

/* The USB devices under a bus or hub that are set up, hubs' included; keyboards counted apart. */
static int usb_count(struct udevice *parent, int *keyboards)
{
	struct udevice *child;
	int n = 0;

	device_foreach_child(child, parent) {
		if (!device_active(child))
			continue;
		if (device_get_uclass_id(child) == UCLASS_KEYBOARD)
			(*keyboards)++;
		if (device_get_uclass_id(child) == UCLASS_BLK || device_get_uclass_id(child) == UCLASS_BOOTDEV)
			continue;
		n++;
		if (device_get_uclass_id(child) == UCLASS_USB_HUB)
			n += usb_count(child, keyboards);
	}
	return n;
}

/* `mind_usb count`: the devices the host found, the root hub's included, in mind_usb_count (0 without a bus). */
static int usb_devices(void)
{
	struct udevice *bus;
	int n = 0, keyboards = 0;

	if (!uclass_find_first_device(UCLASS_USB, &bus) && bus && device_active(bus))
		n = usb_count(bus, &keyboards);
	printf("USB: %d devices set up (the root hub's included), %d of them keyboards\n", n, keyboards);
	env_set_ulong("mind_usb_count", n);
	return 0;
}

#ifndef CONFIG_MIND_SD_WCN
/* The gadget's fastboot ends by itself at a deadline, which `mind_usb keep N` moves; Volume Down ends it too. */
static ulong fb_deadline __section(".data");
static struct cyclic_info fb_cyclic;

static void fb_watch(struct cyclic_info *c)
{
	if (fb_deadline && get_timer(0) > fb_deadline) {
		fb_deadline = 0;
		printf("USB: the gadget's time is up\n");
		g_dnl_trigger_detach();
	}
}

#endif
static int do_mind_usb(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	const char *what = argc > 1 ? argv[1] : "info";
	const char *arg = argc > 2 ? argv[2] : "";
	int ret = 0;

	if (!strcmp(what, "info"))
		usb_info();
	else if (!strcmp(what, "phy"))
		ret = usb_phy(!strcmp(arg, "host"));
	else if (!strcmp(what, "vbus"))
		ret = usb_vbus(!strcmp(arg, "on"));
	else if (!strcmp(what, "chg"))
		ret = usb_chg();
	else if (!strcmp(what, "count"))
		ret = usb_devices();
	else if (!strcmp(what, "bind"))
		ret = usb_bind(!strcmp(arg, "host"));
#ifndef CONFIG_MIND_SD_WCN
	else if (!strcmp(what, "keep")) {
		ulong secs = dectoul(arg, NULL);

		fb_deadline = secs ? get_timer(0) + secs * 1000 : 0;
		if (secs && !fb_cyclic.name)
			cyclic_register(&fb_cyclic, fb_watch, 500 * 1000, "mind_usb_keep");
		printf("USB: the gadget stays %lu s\n", secs);
	}
#endif
	else
		return CMD_RET_USAGE;
	return ret ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
}

U_BOOT_CMD(mind_usb, 3, 0, do_mind_usb, "the POCO C40's USB (100005-MOB-0029)",
	   "info | phy host|gadget | vbus on|off | chg | count | bind host|gadget | keep SECONDS");
