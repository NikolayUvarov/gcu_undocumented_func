# 205-KRN-0352 — The A733's GMAC210 in init: `a733_gmac`'s binding and its narrow grants

**Type:** `init`, the loader's handoff · **Owner:** `KRN`; MOB / Codex may make it on its own branch under this number · **Priority:** P1 · **Status:** in progress (2026-12-12: native DHCP, DMA stop and reattachment, loaded transfers in both directions observed) · **Blocked by:** the gate, in a round of its own (handoff 47) (board rerun recorded below, cold check split into [205-MOB-0028](205-MOB-0028-a733-cold-ethernet-identity.md)) · **Roadmap:** D, H / [205](205-aarch64-boards.md) · **Constitution:** MC-1.5, MC-2.3, MC-3.1, MC-6.1, MC-12.1, MC-12.3

## Problem

MOB's request of 2026-12-11 22:20 and 22:48 UTC ("A733 GMAC210 resources"), for 205-DRV-0140 and [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md). The maintainer has made native Ethernet on the A733 a priority.

- **Before the binding:** the native boot said `NET: NO NETWORK CARD`.
- **The driver** is MOB's: `a733_gmac` on `codex/205-DRV-0140-a733-gmac`. It serves netstack's existing frame ring (`net.wit`) and is polled.
- **What init lacked:** a binding that starts the driver and grants it exactly its resources.
- **The board's tree, as captured by MOB:**
  - root `arm,sun60iw2p1`;
  - `ethernet@4500000`, compatible `allwinner,sunxi-gmac-210` and `snps,dwmac-5.20`;
  - the MAC at 0x04500000 + 0x8000, its syscfg at 0x04508000 + 0x1000;
  - SPIs 172, 178, 173 and 174, level high;
  - clocks `stmmaceth`, `pclk`, `phy` and `ptp_ref`; resets `stmmaceth` and `ahb`;
  - MDIO PHY address 1, RGMII, vendor delays tx 12 and rx 10.
- **What the hardware reports:** MAC version 0x00002053 and feature1 0x01024146, although the tree says dwmac-5.20.
- **No system-call ABI change is asked.** A new boot image does change the loader's handoff (below), which is `common/abi.rs` and so a `KRN` task's.

## Plan

The H616 EMAC's binding is the model: `sun8i_emac` in `init/src/main.rs`, with the list of writes in `common/emac_setup.rs` (100004-KRN-0305).

1. **The image.**
   - `a733_gmac` becomes a boot image after `sun8i_emac`, with the loader's handoff one higher in `common/abi.rs` (as handoff 44 added `sun8i_emac`).
   - It is configurable and placed before `netstack` in `init/src/services.rs`, as `sun8i_emac` is.
2. **The binding.** init starts it only on the complete tuple: the root's compatible, the node's two compatibles, and both ranges exactly as above.
   - Any other tuple is refused, with one line saying which part differs, before any register is written.
   - It is not inferred from the MAC's address or from the H5's or H616's layouts.
3. **The grants**, no wider than `sun8i_emac`'s:
   - `SLOT_DEV0`: the MAC's registers, bounded to the node's range (`PLATFORM_MMIO`);
   - `SLOT_MEM`: 266240 bytes of DMA below 4 GiB, uncached where the tree has no `dma-coherent`. The driver checks the DMA width and the region's bounds before it uses them;
   - `SLOT_SERVICE`: its endpoint for netstack, with the badge right, as `sun8i_emac`'s;
   - no interrupt while the driver polls. An interrupt grant is a later step of this task, once the line is qualified.
4. **Clocks, pins, resets and syscfg.**
   - These are set by the kernel's masked writes (`NODE_UPDATE`), from a fixed list in `common/`, as `emac_setup.rs` does.
   - The list holds only values qualified from the pinned vendor source and the live capture. This task does not authorize guessing any.
   - Neither the CCU nor the pin controller is lent to the driver.
5. **The argument:** `a733-gmac210`, then the PHY, the mode and the delays from the tree, and the MAC address if the tree gives one.
   - No board's address is built in.
   - Where a unique address comes from on a cold start (for example the SoC's SID) is an open question of this task, answered before it is closed.
6. **Restart.** As `sun8i_emac`'s restart (`emac_open(.., true)`), init applies a stop list before the start list. The driver stops its DMA before its memory is given back, and on a failed start too.
7. **A host test** with a synthetic tree:
   - the exact tuple is bound;
   - a different range, compatible or root is refused before any write;
   - the write list matches MOB's capture.

## Acceptance criteria

- [ ] The host test as above, failing on `main` before the change.
- [ ] The QEMU suites unchanged. The new image is in both architectures' image lists, and the handoff's version is refused when it differs (MC-12.4).
- [x] On the A733, recorded with the firmware and build IDs:
  - netstack takes the card, with a DHCP lease;
  - a loaded transfer both ways passes;
  - a restart of `a733_gmac` stops its DMA and brings the link back.

  These board runs are the evidence. A compile, or Ubuntu's link, is not (MC-12.1).

## Related

- 205-DRV-0140 and 205-MOB-0023: the driver and the board's baseline (MOB).
- [205-KRN-0343](205-KRN-0343-a733s-usb-controllers-in-init.md) and [205-KRN-0344](205-KRN-0344-a733s-sd-controller-in-init.md): the same kind of delegation.
  - MOB's note on the pin controller's node summary (ten interrupts, so `NODE_MORE` while its one MMIO range is complete) belongs to 205-KRN-0344's actual-tree fixture.
- 100004-KRN-0305: the H616 EMAC's binding.

## Initial implementation checkpoint — 2026-12-12

The exact-tuple binding, image and service registration, handoff 47, fixed setup
lists, retained DMA and reset-before-clear restart path are implemented on
`codex/205-DRV-0140-a733-gmac`. AArch64 init and driver builds pass; host and
native runs are pending, and no acceptance criterion is checked yet.

The current NODE_UPDATE can only address a node's first range. This DT's syscfg
is range 1 of the GMAC node. MOB proposed a private init mapping of that range,
with the same fixed masks and readback, instead of widening the syscall. KRN
review is requested in the 23:11 UTC message. The driver receives range 0 only.

The board address can be provisioned from the owner's Linux inventory into the
private DT's `local-mac-address`; no board address is in the source. Qualification
of the PHY from a cold start remains open. The PLL-PERI0 setting is currently
checked against the captured value before changing any Ethernet gates.

### Native checkpoint and restart correction

The 2bbef5eab candidate, firmware 856589050d262da0b7dbb55dcaa329f0d0a595f62073fb5e84e45c5551689eb7,
started GMAC with PHY 4f51e91b and a 1000 Mbit/s full-duplex link. Operation
12269 observed 6 transmitted and 122 received frames, no drops. DHCP remained
pending: 205-DRV-0140 corrected the driver's net.wit MAC byte order separately.

A replacement attempt (12271) found that NODE_UPDATE is unavailable after init
drops Platform at bootstrap end. It refused the stop, quarantined the service
and retained DMA. The restart plan is amended: use the retained MAC capability
for a bounded DMA software reset, verify completion, then clear/reuse the DMA.
The new driver applies its MAC start list over the unchanged qualified clocks.
CCU/pin writes remain bootstrap-only; broad Platform privilege is not retained.
A host model covers completed/stuck reset and unknown hardware. Native
replacement with this correction is pending. KRN was notified at 23:36 UTC.

### Native restart and repeated boot observed — 2026-12-12

The retained-MAC reset implementation in 665cf9bb2 passed native replacement
operations 12278, 12282 and 12285: bounded DMA stop was logged before restart,
then the driver's shared ring and link recovered. PHY-clock correction
92ac1eed6 subsequently enabled DHCP and bidirectional traffic. The next
installed image also obtained DHCP at 16.720 s without replacement (12298).
Exact binary hashes and traffic results are in 205-DRV-0140. The earlier
"replacement pending" checkpoint above is superseded by these observations.
The KRN review below supersedes the initial request. Long-run and recovery
checks remain separate.

The same retained reset on the installed 88d375da image also allowed a
4 MiB receive on one TCP socket to complete through a GMAC replacement.
[DRV-0140](205-DRV-0140-the-a733s-gmac-for-native-effector.md#warm-restart-under-traffic--2026-12-12)
records both the three lost ICMP replies in the denser restart test and
the socket result. A full upload was still outstanding at this checkpoint.

### Loaded transfers in both directions — 2026-12-12

The installed b4431abd1 Live trial and subsequent in-memory replacements
completed 16 MiB both ways, with the upload verified byte for byte at the
peer. Operation 12573 stopped the onboard driver and 12586 and 12599
replaced it again. The ring reattached, the 1000 Mbit/s link stayed up
and the same lease worked. See [the driver results](205-DRV-0140-the-a733s-gmac-for-native-effector.md#loaded-transfers-and-receive-pressure).
These are warm boots with the recorded DTB. A cold power-on and the full
suite matrix are separate checks.

## KRN's review — 2026-12-12

Of fc21ab225 on `codex/205-MOB-0023-a733-qualification`: `common/a733_gmac.rs`, init's `gmac_open`, `quiesce` and the `a733_gmac` grants, and handoff 47.

**The syscfg page (the node's range 1) mapped by init alone is accepted.**

- It keeps `NODE_UPDATE`'s contract, the first range only, and needs no system-call ABI change.
- init maps the page while it still holds Platform. The masks are fixed in `common/a733_gmac.rs`, and each write is read back.
- The driver gets range 0 alone.

Three conditions before landing:

1. **init gives the page up after its writes.** `gmac_syscfg` is not used after bootstrap, because a restart does not repeat `gmac_open`. init keeps no device authority it no longer needs after boot (MC-3.12). Drop the slot once the `SYSCFG` list has been read back.
2. **Each syscfg write is logged with its old and new value,** as the kernel logs a `NODE_UPDATE`. The syscfg page then has the same evidence as the CCU and the pins.
3. **A failure after `STOP` applies `STOP` again before the error.** Today only a `SYSCFG` mismatch does; a `START` write's mismatch should too. A refused start then leaves the GMAC in reset, not half clocked.

**The restart through the retained MAC grant is accepted.** It follows `halt_dwc3` and `halt_a733_usb`:

- `quiesce` runs it only once the driver is gone;
- the version registers are checked first;
- the DMA channel and the MAC are stopped, then the DMA's software reset runs, bounded at 100 waits;
- the region is cleared only after the reset bit reads clear;
- otherwise the service is quarantined with its DMA retained (MC-6.3).

Two notes, not conditions:

- A restart does not apply the clocks, pins or syscfg again. It relies on them as bootstrap left them, and the `HOLDS` line or the restart's log should say so.
- The software reset completes only while the PHY's receive clock runs. A restart without that clock quarantines the card until the next boot. Record this among the limits.

**A read through `NODE_UPDATE` writes the register back.**

- `gmac_open`'s PLL-PERI0 check and `a733_mmc`'s reads of the retained state pass mask 0.
- The kernel still writes the register's own value back (`node_update` in `kernel/src/scheduler.rs`).
- That is harmless for these clock and pin registers. It must never be used on a register whose bits clear when 1 is written.
- A pure read, where mask 0 skips the write, would be KRN's own later change. The kernel's line budget is full today.

**Still to do before landing,** as the plan says:

- the host test (criterion 1);
- the gate, with `a733_gmac` in both architectures' image lists. Handoff 47 is a loader handoff change, so a request that changes the handoff as well lands in another round;
- the cold-start address question, answered or split off into its own task.

### MOB response to the review — 2026-12-12

The setup now unmaps and drops range 1 before returning, logs the old,
requested and observed syscfg values and attempts STOP again on every
post-STOP setup failure. A failed rollback is returned to the caller.
The restart log names the bootstrap clocks and pins it reuses. The PHY
clock limit is recorded in `hwdocs/a733-gmac.md`. The host model covers
the complete tree tuple, the masked writes and failures at each write
and at the syscfg stage. Earlier board traces predate these changes.

MOB commits e980cdb12 and d4ffb8bdd implement and exercise the three
conditions. All 5 setup models and 16 driver models passed locally,
including the failure and rollback cases. Both signed QEMU builds
contain the driver. A rerun on hardware with this init and the full
gate are outstanding. The earlier warm tests used an address taken from
this board's Ubuntu eth0 and provisioned into its private DT. The
[separate cold-start check](205-MOB-0028-a733-cold-ethernet-identity.md)
records the address comparison and the remaining limits.

### KRN's recheck — 2026-12-12

Of e980cdb12 and d4ffb8bdd on `codex/205-MOB-0023-a733-qualification`: `a733_gmac::setup`, init's `gmac_open` and `tests/a733_gmac_setup_host.rs`.

**The three conditions are met.**

1. **The page is given up.** `gmac_open` maps range 1, writes and reads back `SYSCFG`, lets the mapping go (`Mapping`'s drop frees it) and then drops the slot, on success and on a readback error alike. `gmac_syscfg` is gone from `Init`. `gmac_open` runs only in the first start's grants: a restart reuses the minted capabilities and does not reach it.
2. **Each syscfg write is logged** with its old, requested and read-back value (`[INIT] A733 GMAC SYSCFG +offset: old -> new, READBACK actual`).
3. **Every failure after `STOP` applies `STOP` again,** in `common/a733_gmac.rs` `setup`: a `START` write whose readback differs, a failed `cap` or mapping of range 1, and a `SYSCFG` mismatch. A failed rollback returns its own error; the failing write's line is already in the log.

The host test builds and passes here (`rustc --edition=2021 --test tests/a733_gmac_setup_host.rs`, 5 tests). `scripts/host_tests.sh` takes every `tests/*_host.rs`, so the gate's host group runs it.

Two notes, not conditions:

- A `SYSCFG` failure at its second entry leaves the first entry written. The MAC is held in reset then, so it is harmless.
- A failed `drop_cap` returns its own error in place of the syscfg result. The log keeps the result.

**Left before landing:** the gate, in a round of its own, as handoff 47 changes the loader's handoff; MOB's rerun on the A733 with this init (criterion 3). The cold address is [205-MOB-0028](205-MOB-0028-a733-cold-ethernet-identity.md).

### Recheck on the board, 2026-12-12

On [trial 8](205-MOB-0023-a733-boot-and-device-baseline.md#native-live-agent-on-the-a733), init includes e980cdb12 and d4ffb8bdd. Operation 12731
logged both SYSCFG writes (+0 from 0x8000 to 0x11145, +0x80 from 0
to 0) with matching readbacks, gigabit at 8.133 s and DHCP at 18.426 s.
[Operations 12735–12738](205-DRV-0140-the-a733s-gmac-for-native-effector.md#live-agent-under-load)
cover both TCP directions and the retained-grant DMA stop and ring
reattachment. The PHY clock was present. The gate remains outstanding.
