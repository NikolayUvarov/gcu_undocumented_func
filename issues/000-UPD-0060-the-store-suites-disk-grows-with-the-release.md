# 000-UPD-0060 — The `updatestore` suite's store disk grows with the release: round 233's pin of release 6 refused for its quota

**Type:** tests (`tests/qemu_smoke.py`) · **Owner:** `UPD` · **Priority:** P1 · **Status:** in progress · **Blocked by:** — · **Main task:** — · **Constitution:** MC-12.1, MC-12.2

## Problem

Round 233's candidate (6ea1bb07b027) failed the `updatestore` suite on both architectures:
- `x86: the updater and an update through the link` on acc1;
- `aarch64: the updater and the modes` on acc2.

Both failed at the same step. After `update fetch` staged release 6, the updater logged `STORE: VERSION 6 NOT KEPT: THE PIN REFUSED (Some(Quota))`. `STORE KEEPS VERSIONS 6, 5` never came.

The cause is the size of the suite's store disk.
- **The disk is fixed.** The suite gives the block store a blank disk of 96 MiB.
- **The quota.** Each owner may retain three quarters of the medium (MC-4.11): 72 MiB here.
- **How a pin is counted.** The updater's two pins retain two roots, and each root is counted at its whole size, although release 6 shares all but two files with release 5.
- **Before the round:** release 5's tree was 33.7 MB on x86 in round 230, so both fit.
- **In the round:** the requests added programs (`agent`, `msg`, `msgd`, `mail`, `mast`, `ask`, `mgit`, `tgtxt` among them). Release 5's tree grew to 39.6 MB on x86 and 39.3 MB on aarch64, and two trees passed the quota.

It is not those requests' code: a request may add a program. The suite sized its disk for a release of the day.

## Plan

- The suite sizes the store's disk from the two releases' trees, as `tree_of` counts them:
  - room for two of the larger within three quarters of the medium, and 16 MiB to spare;
  - at least 96 MiB, as before.
- The updater and the store do not change.

## Acceptance criteria

- [ ] Round 233's candidate with this change: the `updatestore` suite passes on x86 and on aarch64, in a landing gate.

## Related

- 351-UPD-0033: the updater keeps its releases in the block store.
- 000-UPD-0057: the suites' slot images leave room to stage a release, the same kind of fixture limit.
