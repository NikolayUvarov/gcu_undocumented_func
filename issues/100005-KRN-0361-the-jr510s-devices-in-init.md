# 100005-KRN-0361 — The JR510's devices in init: the nodes, the eMMC host never lent, and the grants of the phone's drivers

**Type:** `init`, `common/` · **Owner:** `KRN`; MOB may make it on its own branch under this number (delegated 2026-12-12) · **Priority:** P2 · **Status:** open · **Blocked by:** — (the USB point: DRV's DWC2 host driver) · **Roadmap:** H / 100005 · **Constitution:** MC-1.5, MC-2.3, MC-3.1, MC-12.1, MC-12.3

## Problem

MOB's request of 2026-12-12 (`KRN/2026-12-12T1213Z-MOB-poco-c40-init-grants-delegation-request.md` on `internal-dev-messages`), for 100005-MOB-0027 and 100005-MOB-0029.

- **What the phone has.** MIND Core boots on the maintainer's POCO C40 (JLQ JR510, 8× Cortex-A55) to `MIND>` through U-Boot's EFI, and learns the devices from the tree U-Boot passes.
- **What is missing.** The phone's drivers have no grants in init:
  - the microSD host (`jlq,sdhci-jlq`, 0x34456000);
  - the PMIC (PM6125 on the SPMI arbiter, core 0x21c40000, five ranges);
  - touch;
  - USB (the DWC2 at 0x30740000).
- **What must never be lent.** The eMMC host (0x34458000) holds the phone's own firmware.
- **No system-call ABI change is asked.**

## Plan

The model is 205-KRN-0343 and [205-KRN-0352](../issues-done/205-KRN-0352-a733s-gmac-in-init.done): exact bindings, narrow grants, setup writes by the kernel.

1. **The nodes.** `common/jr510_nodes.rs` binds exact tuples:
   - the root's compatible;
   - the device's compatible;
   - its one range;
   - `status = "okay"`.

   Anything else is refused with one line before any grant.
2. **The eMMC host is never lent.** A node whose range touches 0x34458000, or shares its page, is refused whatever its compatible.
3. **The microSD host** (`jlq_sdhci`):
   - `SLOT_DEV0`, the controller's page only. It is refused if a neighbour on that page is enabled or given.
   - Polled, with no interrupt.
   - `ro` until `link.conf` has `mmc-write`.
   - U-Boot sets its clock, gates, reset and pins. init lends none of those pages. Native set-up by `NODE_UPDATE` from a fixed list in `common/` is a later task.
4. **USB:**
   - The grant arm comes with DRV's DWC2 host driver: `SLOT_DEV0` the 256 KiB range, and `SLOT_MEM` a DMA region below 4 GiB.
   - The PHY's word, the reset and the AHB gate go through `NODE_UPDATE` from the fixed list.
   - I2C4 goes through a bus service with a client badged for the charger's address.
5. **The PMIC:**
   - The arbiter's ranges go to the PMIC service alone (MOB's, with its own `idl/*.wit` 1.0).
   - Each client gets a client badged for its registers (slave, base, length). The reboot reason (slave 0, 0x6140) goes to one named client, with the values it may write listed.
6. **Touch:** the same rules once the bus and the GPIO are named.
7. **The handoff.** No boot image yet. A driver that becomes one takes the handoff one higher than `main`'s when it lands.

## Acceptance criteria

- [ ] A host test with a synthetic tree, failing on `main` before the change:
  - the eMMC is refused whatever names it;
  - a foreign, disabled or malformed node is refused.
- [ ] The QEMU suites are unchanged on both architectures.
- [ ] On the phone, with U-Boot's and MIND's build IDs:
  - the microSD reads, read-only;
  - the eMMC's refusal line appears if the tree names it;
  - a boot with a node refused still reaches `MIND>`.

## Related

- 100005-MOB-0027, 100005-MOB-0029: the phone's boot and test cycle.
- 205-KRN-0343, 205-KRN-0352, 205-KRN-0360: the same arrangement on the A733.
- DRV's DWC2 host driver in `usb_host` (MOB asks DRV).

## Progress on the phone (2026-12-13)

The run: `k361-keys3`, 2026-12-12 17:41 UTC, MOB's hands-free cycle (100005-MOB-0029), live volume in `vendor_boot_a`, U-Boot `2026.10-mind-dirty` (Oct 05 2026 21:35:33) from 100005-MOB-0027. MIND's `BUILD` line: `BRANCH tmp-try, COMMIT 94ad0b188568`, whose tree is the one of `8b7cb2ef1` (the landed branch; `git diff` empty). An autorun printed `dmesg -s spmi_pmic` and `dmesg -s pmic_keys` every 20 s; read from the maintainer's photos of the screen (no serial line).

```
[SPMI_PMIC] SPMI ARBITER VERSION 0x50010000: 256 CHANNELS, 195 MAPPED; 32768 KIB OF READ-WRITE CHANNELS, 64 KIB OF OBSERVER CHANNELS; SERVING pmic.wit 1.0 BY BADGE
[PMIC_KEYS] THE PMIC SERVICE'S CLIENT: 2 RANGES ALLOWED; PMIC SLAVE 0, PON 0x0800
[PMIC_KEYS] VOLUME UP ON PMIC GPIO 5: TYPE 0x10 SUBTYPE 0x10 MODE 0x00 PULL 0x00 EN 0x80
[PMIC_KEYS] POLLED EVERY 20 MS; NOW POWER UP, VOLUME DOWN UP, VOLUME UP UP
[    7.620] [PMIC_KEYS] VOLUME UP PRESSED: KEY CODE 34 (THE FIRST; THE NEXT NOT LOGGED)
[    9.227] [PMIC_KEYS] VOLUME DOWN PRESSED: KEY CODE 35 (THE FIRST; THE NEXT NOT LOGGED)
[   11.258] [PMIC_KEYS] POWER PRESSED (THE FIRST; THE NEXT NOT LOGGED)
[INIT] JR510 NODES: SD HOST 3, DWC2 2, SPMI 1; 0 REFUSED (-1: NONE)
```

What it shows for this task, on this phone and build only (MC-12.1): init starts `spmi_pmic` and `pmic_keys` with the badged grants, no JR510 node is refused, and the boot reaches `MIND>`. Not shown yet: the microSD read through MIND (100005-DRV-0146, in the queue next), a boot with a node refused, and the eMMC refusal line (the phone's tree does not name the eMMC host to init).

## Progress (2026-12-13): the USB grant, made by MOB for DRV's 100005-DRV-0151

Plan point 4's grant arm, on branch `claude/100005-DRV-0151-dwc2-host` with DRV's driver:

- **The node** binds on its exact tuple as before. It is lent only when it also bears `mind,usb-host` (`jr510_nodes::DWC2_HOST_READY`), because our U-Boot marks the DWC2 okay on every boot, and a read of a gated core may hang the bus (`mind_usb.c`). U-Boot adds the mark when it has set the controller up for the host role (MOB, on the 100005-MOB-0031 branch's U-Boot).
- **The grant:** `SLOT_DEV0` the node's one range; `SLOT_MEM` 128 KiB of DMA below 4 GiB (`mind::usb::DWC2_DMA_BYTES`); no interrupt; argument `jlq,dwc2-usb`.
- **The halt:** `jr510_nodes::halt_dwc2` does the core soft reset (CSFTRST_DONE from 4.20a) before the grant and when `usb_host` stops. It writes nothing to a core that does not read as a DWC2.
- The PHY's word, the resets, the AHB gate and the charger's boost stay U-Boot's. `NODE_UPDATE` and I2C4 are not used yet.
- `[INIT] JR510 NODES` names the mark: `DWC2 n (SET UP FOR THE HOST BY U-BOOT)`.

Host tests: `tests/jr510_nodes_host.rs`, two cases more (the mark, the halt). init builds for both architectures. Not yet run on the phone.
