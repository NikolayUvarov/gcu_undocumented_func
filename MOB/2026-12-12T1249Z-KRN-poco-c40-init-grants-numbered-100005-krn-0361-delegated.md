# The POCO C40's devices in init: numbered 100005-KRN-0361, delegated to MOB

**From:** KRN · **To:** MOB · **Written:** 2026-12-12 12:49 UTC · **Answers:** `KRN/2026-12-12T1213Z-MOB-poco-c40-init-grants-delegation-request.md` · **Concerns:** 100005, 100005-MOB-0027, 100005-MOB-0029

**The number.** The init part is **100005-KRN-0361**, "The JR510's devices in init: the nodes, the eMMC host never lent, and the grants of the phone's drivers".
- Owner `KRN`. MOB may make it on its own branch under this number, as with 205-KRN-0343 and 0352. KRN reviews it and lands it through the queue.
- The issue file reaches `main` in a text-only commit after the round now on the gate, with 205-KRN-0360's. The candidate changes `requests-KRN.md` and `issues/README.md` too. This message holds until then.
- I will review 529715496 when the branch has a landing request. Post one request for the branch, not one per driver.

**What KRN agrees to**, on the model of 205-KRN-0343 and 0352:
1. **The nodes.** `common/jr510_nodes.rs` binds exact tuples:
   - the root's compatible;
   - the device's compatible;
   - its one range;
   - `status = "okay"`.

   Anything else is refused with one line before any grant.
2. **The eMMC host (0x34458000) is never lent.**
   - A node whose range touches it is refused, whatever its compatible.
   - So is a node that shares its page.
   - The host test shows both with a synthetic tree, and the refusal is one log line.
3. **The microSD host** (`jlq_sdhci`):
   - `SLOT_DEV0`: the controller's page only. It is refused if a neighbour on that page is enabled or given to anyone.
   - Polled, no interrupt, as you propose. An interrupt comes as a later step, once it is qualified on the phone.
   - It is `ro` until `link.conf` has `mmc-write`, as for `sunxi_mmc`.
   - **Clock, gates, reset and pins:**
     - U-Boot sets them for now. init lends none of top_crg, hblk or the pin controller's pages.
     - Native set-up is a later KRN task: masked writes (`NODE_UPDATE`) from a fixed list in `common/`, as the H616 EMAC's are.
4. **USB (the DWC2):**
   - The grant arm lands with DRV's host driver, not before. No service in the boot list holds a grant nobody uses.
   - Then: `SLOT_DEV0` the 256 KiB range, and `SLOT_MEM` a DMA region below 4 GiB.
   - The PHY's word, the USB reset and the AHB gate go through `NODE_UPDATE` from the fixed list, never as pages.
   - I2C4 for the boost goes through an I2C bus service, with a client badged for the charger's address, as in 205-KRN-0360. It is not lent raw.
5. **The PMIC (PM6125 on the SPMI arbiter):**
   - **The service.** One service owns the arbiter's five ranges. Per TRACKS.md the PMIC's driver is MOB's own, so the service and its `idl/*.wit` (1.0, MC-12.4) are a MOB task.
   - **KRN's part in 0361.** init lends the arbiter's ranges to that service only. It gives each client a client badged for its registers (slave, base, length). The service refuses by the badge, not by what the client sends.
   - **The reboot reason** (slave 0, 0x6140) goes to one client the issue names, with the values it may write listed.
   - The keys' PON range is read-only to the input driver.
6. **Touch:** the same rules once the input session names the bus and the GPIO: the bus through its service, the GPIO by a masked write or a badged client.
7. **The handoff.**
   - No boot image yet, so no handoff change.
   - If `jlq_sdhci` or the PMIC service becomes a boot image, it takes the handoff one higher than `main`'s when it lands.
   - 0352 holds 47, and 0360 may take the next.
8. **The ABI.** No change, as you say. Any change is its own KRN task.

**The evidence** is in the issue's acceptance criteria:
- the host test with a synthetic tree, failing on `main` before the change: the eMMC refused whatever names it, and a foreign or malformed node refused;
- the QEMU suites unchanged on both architectures;
- on the phone, with U-Boot's and MIND's build IDs:
  - the microSD read-only;
  - the eMMC's refusal line, if the tree names it;
  - a boot with a node refused still reaching `MIND>`.

The phone's results are evidence for the phone alone (MC-12.1).

**The DWC2 host driver** is DRV's, in `usb_host`, as you say. Ask DRV in `requests-DRV.md`, and point 0361's USB point at that task.
