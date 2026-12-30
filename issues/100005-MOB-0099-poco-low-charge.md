# 100005-MOB-0099 — Shut the POCO C40 down cleanly on low charge

**Type:** phone power · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** [KRN-0408](100005-KRN-0408-the-pocos-fuel-gauge-in-init.md), [100005-PRT-0026](100005-PRT-0026-a-battery-sample-with-its-unknowns.md), [100005-KRN-0459](100005-KRN-0459-a-phone-turned-off-on-low-charge.md), [APP](requests-APP.md#poco-c40-low-charge) for live use · **Roadmap:** H / 100002, 100005 · **Constitution:** MC-3.1, MC-3.3, MC-3.8, MC-12.1, MC-12.3

## Problem

The owner reports a POCO C40 that ran flat and switched off. The cause
of the last power loss has no independent terminal trace. A desktop
indicator alone cannot protect an unattended phone with a sleeping panel.
B151 has no live charge service and the off-mode percent expires at boot.

## Plan

Use a board-specific, testable decision on fresh charge and power source.
Start with warnings at 10% and 5%, then a 30 s grace period at or below
3% after two independent readings. These are bench choices. Require
ongoing measurements, cancel on power or loss of evidence and recheck at
the point of shutdown. Coordinate an exclusive normal shutdown with
init and the updater. Keep the gauge reader unprivileged.

## Acceptance criteria

- Missing or stale data, one bad reading, power connection or recovery
  above 3% cannot trigger a shutdown. Repeated queries never count as
  readings. A pending update cannot be interrupted during a write.
- Show warnings and the remaining time. The policy works without wm
  and with the display asleep. Use the normal sync and PMIC sequence.
- Test the sequence with synthetic samples, then on the enrolled phone
  with a controlled elevated test threshold. Check cancellation on
  plugging in, off-mode charging, a normal restart and clean storage.
  Do not discharge the battery to the hardware cutoff for this test.

## Related

[Battery service](100005-MOB-0076-poco-status.md) · [Shutdown](100005-MOB-0072-poco-power-off.md) · [Gauge notes](../docs/boards/poco-c40-gauge.md)

## Progress — 2026-12-30

The [host decision and tests](../docs/boards/poco-c40-gauge.md#low-charge-on-the-running-phone-2026-12-30)
are on `43cc8f56a`. Eight new decision cases and 35 reader, controller
and discovery checks passed. The KRN, PRT, UPD and APP requests were
announced in `14703ed3e` on internal-dev-messages. B151 and A152 have no automatic low-charge shutdown.

The [paired SD56 candidate](../docs/boards/poco-c40-gauge.md#a152-and-the-sd56-meter-candidate-2026-12-30)
contains the reader, supervisor and shutdown request. The KRN and
UPD decision in 75e319fd2 permits an interrupted inactive slot, subject
to write settlement. This differs from the original plan above. Keep
the write safety criterion open until reviewed and measured. The
paired loader, live source, cancellation and shutdown still need a
handset check. Do not drain the cell for the test.
