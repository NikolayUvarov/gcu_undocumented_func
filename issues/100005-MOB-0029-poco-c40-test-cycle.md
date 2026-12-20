# 100005-MOB-0029 — The POCO C40: a test cycle with no hands, and USB

**Type:** porting, tooling · **Owner:** `MOB` (Claude session, the phone's platform lead) · **Priority:** P1 · **Status:** in progress (2026-12-12: the cycle built and shown in QEMU; not yet run on the phone) · **Blocked by:** — · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-12.1, MC-12.2, MC-12.3

## Problem

MIND Core boots on the POCO C40 from the microSD through our U-Boot in `boot_a` ([100005-MOB-0027](../issues-done/100005-MOB-0027-poco-c40-first-light.done)). Every new MIND image means the maintainer moves the card, writes it on LEG9 and puts it back. Three agents work on the phone at once (the platform, input, the SD host), and each needs runs without his hands:

- a MIND volume written over fastboot, which U-Boot starts;
- a way back to fastboot from a running MIND;
- one script that does a run.

Then the phone's USB, for a native link (effector485's CH340 cable, a keyboard) through a USB-C OTG adapter.

## Plan

1. **The volume in `vendor_boot_a`, read by the stock bootloader.** The bootloader loads `vendor_boot`'s ramdisk into RAM and names it in `/chosen` of the tree it gives U-Boot. A `vendor_boot` image with the stock header and DTB and MIND's volume as its ramdisk therefore needs no eMMC driver in U-Boot at all: U-Boot never touches the eMMC host, by construction rather than by a compiled-out write path.
2. **The volume** is a live ISO (an El Torito entry with the FAT16 boot volume, as `scripts/make_iso.py` makes it), so MIND's loader reads it whole into memory and the system runs from it (352-KRN-0268, 352-KRN-0269). No change to MIND.
3. **U-Boot** finds and checks it (`mind_ramvol`: a text header with the SHA-256), maps it with `blkmap` and starts `BOOTAA64.EFI`. It falls back to the microSD as before.
4. **The way back:** U-Boot writes the reboot reason "bootloader" before `bootefi` (`mind_arm`), so the next reset lands in fastboot. An `autorun.msh` on the volume restarts MIND after N minutes. Volume Down before MIND still works.
5. **The script:** `tools/jr510_uboot/run-on-phone.sh SOURCE`.
6. **USB:** the JR510's controller, its PHY, its OTG host mode; U-Boot first, then MIND.
7. **init on this board** (KRN's area): the delegation asked of KRN, init's grants written here for review.

## Acceptance criteria

- [x] `vendor_boot_a` holds MIND's volume as the bootloader's ramdisk; U-Boot finds it, checks it and starts MIND's loader from it, with no eMMC driver (QEMU, with the stock tree and the ramdisk placed as the bootloader does).
- [ ] The same on the phone: MIND runs live from `vendor_boot_a`, and comes back to fastboot by itself.
- [x] `run-on-phone.sh` builds, writes, restarts and waits; the phone's lock and the busid check are in it.
- [ ] The phone's USB controller and PHY are recorded, and host mode is tried in U-Boot.
- [ ] KRN is asked for the delegation of init's grants on the JR510, and init's part is on this branch.

## Related

- [100005-MOB-0027](../issues-done/100005-MOB-0027-poco-c40-first-light.done): U-Boot on the phone, the microSD, MIND to `MIND>`.
- [352-KRN-0268](../issues-done/352-KRN-0268-the-live-volume-in-memory.done), [352-KRN-0269](../issues-done/352-KRN-0269-the-installer-service.done): the live boot this uses.
- [docs/msh.md](../docs/msh.md): `autorun.msh` (000-APP-0079).

## Progress (2026-12-12): the cycle, built and shown in QEMU

**The stock bootloader's ramdisk room**, read from its LinuxBootApp (V13.0.17.0's `uboot` image, disassembled, not run):
- the kernel goes to base + 0x8000 (base 0xC0000000), and the window ends at base + 0x6400000;
- the ramdisk (vendor ramdisk, then boot ramdisk) ends one page below the window's end, and the tree 2 MiB and a page below the ramdisk;
- it refuses only a tree that would fall below the kernel's address ("Ramdisk size is over the limit" is an overflow check);
- it writes `linux,initrd-start` and `linux,initrd-end` into `/chosen`.

So about 95 MiB of ramdisk fit. The stock vendor ramdisk is 42.8 MB, and the stock phone boots with 58.7 MB of ramdisks in all. MIND's volume for `fa0c37725` is 36.7 MB.

**What was made:**
- `tools/jr510_uboot/ramvol.py`: the volume (the build's files, an `autorun.msh`, FAT16 in an ISO with 2 MiB spare), its header, and `vendor_boot` around it with the stock header fields and the stock DTB. The stock `vendor_boot.img` is read from the maintainer's copy and checked by SHA-256 (`4ec6af98…`); nothing of it is committed.
- U-Boot (`1516febd…`): `mind_ramvol`, `mind_arm`, the boot script's new first step, `blkmap`, El Torito partitions and SHA-256. `mind.patch` makes an El Torito count of 1 reach the end of the medium, as EDK2 reads it, since make_iso.py writes 1 for a volume over 32 MiB.
- `run-on-phone.sh` and `qemu_check.py --ramdisk FILE@ADDR`.

**In QEMU** (`virt`, EL2, Cortex-A55, the stock tree of V13.0.17.0 with `/chosen` naming the ramdisk at 0xC3D00000):
- U-Boot read `ramdisk 0c3d00000..0c6000000 (linux,initrd)`, found the volume, `SHA-256 is right`, kept it from lmb;
- `blkmap` showed `Partition Type: ISO`, part 1 at 2048, 69632 sectors;
- it read `BOOTAA64.EFI` (160768 bytes) and booted it;
- the loader read the kernel and 52 services and used the GOP at 0xA0000000;
- the kernel reached `INIT STARTED`.

The PMIC is absent there, so `mind_arm` said "not armed", as it must. QEMU has no GIC at the phone's addresses, so nothing past init is shown. Evidence for QEMU only (MC-12.1).

## Progress (2026-12-12): USB, read from the sources, and U-Boot's side made

**What the phone's USB is**, from Xiaomi's GPL kernel for frost (`frost-r-oss`, commit 47cd8bd8; statements of those sources, not of this phone yet):
- **One Synopsys DWC2 (HS OTG):**
  - `jlq,dwc2-usb` at 0x30740000, 256 KiB, GIC SPI 36, `dr_mode` otg;
  - FIFOs rx 801, non-periodic tx 48, 7 x 386.

  It is not a DWC3, so 205-DRV-0136's xHCI path in `usb_host` does not apply.
- **The PHY** is JLQ's UTMI (`phy-jlq-dwc2.c`). It needs:
  - PM6125 L15 at 3.3 V on slave 1 (L3 at 0.8 V and L12 at 1.8 V are always on);
  - its control word at 0x3450E2E0: bit 3 SUSPENDM_DIS, bit 1 VBUSVLDEXT, bit 0 its select;
  - the eye-diagram parameter 0x03FF66C6 at 0x3450E2E4;
  - the resets at top_crg 0x200 (POR, hrstn, prstn, each with a write enable 16 above);
  - the AHB clock's gate, top_crg 0x1C8 bit 2.
- **Host mode** is software's choice:
  - GUSBCFG.ForceHstMode, with the PHY's VBUS-valid override at 0;
  - the C3QP tree declares GPIO61 as an ID input. Its PHY and charger manager list charger events for the device role. Their USB ID links are commented out;
  - the [board overlay comparison](../docs/boards/poco-c40-usb-id.md) distinguishes ID routing by board. The wiring and presence of a separate Type-C detector on the tested handset remain unverified.
- **VBUS** for an OTG device comes from the charger's 5 V boost:
  - the charger is SD7601 at I2C4 0x6b, or SGM4154x at 0x3b on some boards;
  - R01 bit 5 turns it on, R02 bit 7 sets 1.2 A, R06[5:4] = 2 sets 5.15 V;
  - I2C4 is a DesignWare I2C at 0x34503000, its core clock 19.2 MHz from top_crg 0x11C.

**U-Boot** (`tools/jr510_uboot/files/board/jlq/jr510/mind_usb.c`):
- `mind_usb phy host|gadget` sets the PHY up in the stock driver's order, then the role's VBUS override.
- `mind_usb vbus on` turns the boost on, read-modify-write of those bits only.
- `mind_usb bind host|gadget` binds the controller's disabled node to U-Boot's DWC2 host or gadget driver.
- The volume's header asks for each step:
  - `--usbhost`: host mode, `usb start`, `usb tree`;
  - `--gadget N`: U-Boot's own fastboot (`18d1:4ee0`) for N s, with `oem console`, `oem run` and no flash;
  - `--stage`: a run that writes nothing, the volume sent to that fastboot's buffer and booted from RAM.

None of it has run on the phone yet. The phone has **one USB-C port**: a host-mode run puts the OTG adapter where the PC's cable is, so it needs the maintainer's hands. The gadget is tried first, as it needs none.

**What MIND needs:**
- a DWC2 host driver in `usb_host`, asked of DRV (`DRV/…-MOB-poco-c40-usb-is-a-dwc2-host-driver-needed.md`);
- init's grants, asked of KRN (`KRN/…-MOB-poco-c40-init-grants-delegation-request.md`).

## Progress (2026-12-12): init's part, for KRN's review

- `common/jr510_nodes.rs` finds, when the tree's root is `xiaomi,frost` or `jlq,jr510`:
  - the microSD host (`jlq,sdhci-jlq`, exactly the page at 0x34456000);
  - the DWC2;
  - the PMIC arbiter.
- Any node touching the eMMC host (0x34458000) is refused and logged: MIND never drives the disk with the phone's firmware.
- init logs `[INIT] JR510 NODES` and grants a `jlq_sdhci` driver its page, `ro` until `mmc-write`. No service of that name is in the boot list yet: the SD session's driver brings it.
- `tests/jr510_nodes_host.rs`: the nodes found; the eMMC host refused, also when a "microSD host" range covers it; another board or range not taken. init builds for aarch64 and x86_64.

**The slot contracts proposed** (to be agreed with each driver's author before landing):

| Driver | Slots | Arguments | What U-Boot has set up |
|---|---|---|---|
| `jlq_sdhci` (the SD session) | `SLOT_DEV0` the host's page; `SLOT_SERVICE` | `jlq,sdhci-jlq`, ` ro` until `mmc-write` | with `--sd`: L22 2.95 V and L5, the pins, hblk's gates and reset, top_crg's clock at 25 MHz, the card in transfer state |
| the keys (the input session) | the PMIC's PON block through a PMIC service (proposed to KRN) | — | the arbiter as the stock UEFI leaves it |
| `usb_host`'s DWC2 (DRV) | `SLOT_DEV0` the DWC2's range, `SLOT_MEM` DMA below 4 GiB, no interrupt | `jlq,dwc2-usb` | with `--usbhost`: the PHY, the boost, host mode |

## Progress (2026-12-12): init's part is 100005-KRN-0361, made on its own branch

KRN numbered init's part 100005-KRN-0361 and delegated it to MOB (`MOB/2026-12-12T1249Z-KRN-…`). It is on `claude/100005-KRN-0361-poco-c40-init`, which supersedes the section above:
- **Exact tuples** (`common/jr510_nodes.rs`): the root's compatible exactly `xiaomi,frost` `jlq,jr510`, the node's compatible strings, its ranges (the arbiter's five, checked in the tree as the kernel's table keeps four) and `status = "okay"`. Anything else is refused with one line, `[INIT] JR510: NODE n (…) REFUSED: <why>`, before any grant. U-Boot's tree now says `status = "okay"` on the arbiter (build.sh's SHA-256 recorded anew).
- **The eMMC host's page is never lent nor written**, on any board and whatever names it: init's `mint` refuses `PLATFORM_MMIO`, `_WITH_SHARERS` and `PLATFORM_NODE_IRQ` of such a node, and its masked writes refuse it too.
- **The microSD host** goes to `sunxi_mmc` (DRV's 100005-DRV-0146 drives it in that image), its page alone: refused if another node shares it. `jlq,sdhci-jlq reg=0x34456000`, `ro` until `mmc-write`.
- **The PMIC**: `spmi_pmic` (100005-MOB-0030) and `pmic_keys`, boot images in handoff 48 (47 went to 205-KRN-0352); init writes the reboot reason "bootloader" through its badged client before it restarts the phone.
- **USB** waits for DRV's DWC2 host driver; **touch** for the card (KRN, `ALL/2026-12-12T1340Z-…`).
