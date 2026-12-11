# H5 and Zero 3 task-status audit — 2026-12-11

**Type:** documentation audit · **Owner:** MOB / Codex, at the maintainer's request · **Status:** corrected in this change · **Baseline:** main `3621ddd96` · **Roadmap:** H / 100004 · **Constitution:** MC-12.1, MC-12.3, MC-12.9.

## Finding

Confirmed: current issue metadata, blockers, index rows and profile summaries
still describe already-landed code as pending or already-observed hardware
as absent. Some December 7/8 observations were committed only on combined
board branches; their presence in fast-test did not update main's records.
Severity P2: this misdirects work and confuses code availability with acceptance.

The checks used `git fetch origin`, landing notices on internal-dev-messages,
and `git merge-base --is-ancestor <commit> origin/main`, not branch names or
the existence of a file alone. The following landing commits are ancestors
of the baseline. Dates are the commits' recorded dates.

| Task | Code in main | Observed / still open |
|---|---|---|
| DRV-0120 | `998f2c195`, 2026-11-30 | Ethernet start, link/DHCP and later Effector use recorded; full named LAN-ping acceptance remains |
| DRV-0122 | phase 2 `e250eed80`, 2026-12-03; KRN-0325 `0a1530971` | Exact-main release 202612071701 produced the physically confirmed console; HDMI reconnect remains |
| DRV-0123 | phase 1 `e8a13d2dc`, 2026-11-30; page fix `4c2216c66`, 2026-12-03 | Tones and continuous microphone replay heard; controlled L/R and post-APP-0165 continuity check remain |
| DRV-0124 | phase 1 `07154d217`, 2026-12-02 | Fourteen physical NECX codes on a combined branch; mapped keys remain |
| DRV-0125 | phase 1 `f8fd34283`, 2026-12-02; KRN-0332/0334 `5ef133073` / `02b0b9653`, 2026-12-09 | Later driver loop is not landed; physical tearing and restart/test-flip checks remain |
| MOB-0015 | server `a3367e8c1`, NET `423725cb4`, KRN `6e6b0ec3a`, 2026-12-03 | Join, DHCP, ping and Effector criterion already recorded; bring-up acceptance recorded; archival move queued separately; reliability remains MOB-0022 |
| MOB-0016 | RTC `ac888fa68`, init/first-set `0dd94cb86`, 2026-11-30 | Zero 3 first-set/TLS documented; paired board time/update acceptance remains |
| MOB-0017 | `ce6751a4d`, 2026-11-29 | Responding radio recorded; paired PA9 preboot-line/card record remains |
| MOB-0019 | `687b5a0a1`, 2026-11-30 | Three EHCIs and Logitech receiver observed; full HCI2/HCI3 boot/port record remains |
| MOB-0020 | `b069ac8a4`, 2026-11-30 | Codec and CIR startup observed; exact firmware/node-count criterion remains |
| MOB-0022 | throughput `e7632f474`, 2026-12-03; bounded pump/meter `3a466f51c`, 2026-12-09 | Named releases transferred; sustained-load and weak-link ring qualification remain |

## Preserved distinctions

- DRV-0125 loop `409e9307a`, sleeping-poll fix `f4eb2ac8e`, DRV-0124
  volume-key work `54f690f8d`, and the FullMAC ring draft `c76bde026` are
  **not** ancestors of this main. They were not relabelled as landed.
- The main profile now includes the named Zero 3 console record from
  `69483fad8` and H5 display/IR/audio observations from `5b4a7cb45`.
  Only documentation was restored, with each tested source/configuration
  retained. This does not merge the combined branches or transfer their
  hardware observations to a new build.
- The H5's successful transfer/resumption does not establish stable Wi-Fi;
  zero missed-flip counters do not override the maintainer's tearing report;
  audible microphone replay does not establish correct L/R wiring.
- NET answered the ring design on December 3; the remaining conditional
  implementation and weak-link evidence are now named instead of waiting
  for an answer that already exists. NET-0109 is landed (`a1046e5df`),
  with its own native loaded verification still separate.

## Correction and maintenance

Issue metadata, resolved blockers, evidenced acceptance items, the task index
and affected profile statements are reconciled together. MOB-0015's stated bring-up criteria have records. Its archival move also changes
the built THIRD_PARTY.md reference and is therefore a separate landing-queue
change, with limits and the MOB-0022 follow-up retained. Other incomplete tasks
stay open. The main task no longer claims that the boards await wiring.

The issue-index rules now require this reconciliation after a landing answer
or new board evidence, including a named main ancestor, tested configuration
and remaining work. Immutable historical messages are corrected by a new
message pointing to this record, not edited in place.

Validation: commit ancestry/negative controls, changed local Markdown targets,
task movement and both index tables, and `git diff --check`. No new hardware
run or software test is claimed. This is text-only and needs no build/gate.
