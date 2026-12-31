# 100005-MOB-0099 — Shut the POCO C40 down cleanly on low charge

**Type:** phone power · **Owner:** MOB · **Priority:** P1 · **Status:** B154 supervisor running, low threshold untested (2026-12-30 UTC) · **Blocked by:** [KRN-0459](100005-KRN-0459-a-phone-turned-off-on-low-charge.md), [APP](requests-APP.md#poco-c40-low-charge) and controlled handset checks · **Roadmap:** H / 100002, 100005 · **Constitution:** MC-3.1, MC-3.3, MC-3.8, MC-12.1, MC-12.3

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
the point of shutdown. Use the final volume settle in init before stopping the file service. Keep the gauge reader unprivileged.

## Acceptance criteria

- Missing or stale data, one bad reading, power connection or recovery
  above 3% cannot trigger a shutdown. Repeated queries never count as
  readings. Settle in-flight writes before stopping the file service. An incomplete inactive slot must not be selected.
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
announced in `14703ed3e` on internal-dev-messages. That host model had no
live inputs or shutdown capability. B151 and
A152 lacked automatic low-charge shutdown.

## B154 handset, 2026-12-30 UTC

The reader and supervisor started with the paired loader. The connected
phone was above the threshold. Verify warnings, cancellation, the final
sample and coordination with update writes before claiming shutdown.
See [boots 207 and 208](../docs/boards/poco-c40-gauge.md#b154-live-charge-2026-12-30-utc).
