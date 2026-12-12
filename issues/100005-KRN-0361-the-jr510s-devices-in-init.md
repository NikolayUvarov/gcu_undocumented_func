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

The model is 205-KRN-0343 and [205-KRN-0352](205-KRN-0352-a733s-gmac-in-init.md): exact bindings, narrow grants, setup writes by the kernel.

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
