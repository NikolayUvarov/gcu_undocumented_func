# 100005-MOB-0061 — POCO C40 signed trial on removable microSD and return to Effector

**Type:** boot, tooling · **Owner:** MOB, delegated init and RTC blockers only · **Priority:** P1 · **Status:** in progress · **Blocked by:** dedicated media and 100005-MOB-0056 · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-9.1, MC-9.3, MC-12.1, MC-12.3

## Problem

[The wired Live test](../issues-done/100005-MOB-0060-poco-usb-net.done) reached Effector but had no writable slot and lost agent state after reset. Ordinary JR510 U-Boot cannot write a trial counter.

## Plan

Keep a separate opt-in U-Boot build with the sole removable host at 0x34456000. Keep the normal build read-only. Bind a fresh trusted host seed to the card's root EFI loader, deliver current UTC for this boot and arm a return to stock fastboot. Use the MIND slot layout on a dedicated removable test card. Keep the normal Android B slot and internal data partitions out of the test.

## Acceptance criteria

- Check both loader variants. On the card variant reject a mismatched root loader. Fresh host time applies only to the volatile clock on the selected JR510 bench.
- Verify the boot volume, log and inactive slot, local update consent, agent identity and owner-signed discovery. Have the server deliver a signed release to the handset through the native gateway.
- Check the record on disk, the trial boot, health confirmation, version and final acknowledgement on the same endpoint. Also test a failed trial and fallback. Record wired tests separately from Wi-Fi.

## Related

[Effector](100005-MOB-0048-poco-effector.md) · [Discovery](100005-MOB-0055-poco-discovery.md) · [Trial accounting](100005-MOB-0056-poco-trial.md)
