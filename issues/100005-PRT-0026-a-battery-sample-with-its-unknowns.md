# 100005-PRT-0026 — A battery sample that says what it does not know

**Type:** interface (`idl/battery.wit`), `battery` · **Owner:** `PRT`; MOB makes it, delegated (2026-12-30) · **Priority:** P2 · **Status:** candidate, hardware checks pending (2026-12-30) · **Blocked by:** — · **Roadmap:** H / 100002, 100005 · **Constitution:** MC-12.3, MC-12.4

## Problem

MOB's request for [100005-MOB-0076](100005-MOB-0076-poco-status.md) and 100005-MOB-0099. `battery.wit` 1.0's `status` is a Smart Battery's full reading. The POCO C40's SH366101 gives a voltage and a percentage. Filling the rest would invent it (MC-12.3).

## Plan

PRT's decisions of 2026-12-30. `mind:battery@1.1.0` adds one call, served by every battery service, and `wm`, the shell's indicator and the low-charge service use it alone:

```wit
/// Where the machine takes its power from: `unknown` when nothing independent of the gauge says so (1.1).
enum supply { unknown, battery, external }
/// Whether the battery fills: `unknown` when the hardware does not say (1.1).
enum filling { unknown, no, yes }
/// One reading (1.1, 100005-PRT-0026). `read-at-ms`: the machine's uptime when the hardware was read. It is the
/// reading's identity: two answers with the same value are the same reading, also after the service restarts.
/// - `percent`: 0 to 100. A reading without it is `unavailable`.
/// - `millivolts`: 0 when not read.
record reading { read-at-ms: u64, percent: u8, millivolts: u16, supply: supply, filling: filling }
sample: func() -> result<reading, error>;
```

- **A failed or old reading is an error, never the last value:** `unavailable` once the last good one is 10 s old.
- **`status` stays for the machines with a Smart Battery.** On the phone it answers `unavailable`.
- **`battery` (ACPI)** fills `supply` from the charger's AC_PRESENT, and `unknown` where only the battery's own discharging bit says so.
- **The phone's reader** serves the same interface under the same service name, so its clients need not know the machine.
- **A USB role, VBUS made by the phone itself, or the reading at boot** say nothing about the supply.

## Acceptance criteria

- [ ] Host tests for both services: an unknown supply, a failed read, a reading grown old, the same identity on repeated calls and a new one after the next read.
- [x] `scripts/mind_idl.py` regenerates the bindings, and the IDL fuzzer passes.
- [ ] `wm` shows nothing for `unavailable`, and no charging mark for `unknown`.
- [ ] On the POCO C40 and the MacBook Pro.

## Integration, 2026-12-30

The reviewed [1.1 binding](../idl/battery.wit) names the record
`sample-data` and the timestamp `sampled-ms`. The phone returns
`sample-only` on `status` so a client can distinguish a sample-only
service from a temporary read failure. The sample API returns
`unavailable` for failure or expiry. See the [interface notes](../docs/api/README.md#phone-power-on-frost).
The ACPI service checks the raw reading before converting its
percentage to the 0 to 100 range for status. The charger and the adapter
are independent supply evidence. Discharge status alone is insufficient.
Registration of the three new types was missing from the exhaustive
test at cd65c0fff. MOB notified ASR in e788c2b8c and added all three.
Hardware checks are pending.

[Host checks and remaining hardware checks](../docs/boards/poco-c40-gauge.md#reruns-and-production-changes-2026-12-30).

ASR accepted the three added type registrations in 32cb49fab. The
default fuzzer, including the new types, passed at 01c9b2daf.
