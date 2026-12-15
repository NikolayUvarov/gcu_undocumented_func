# 100005-MOB-0053 — Keep stale POCO C40 warm logs out of a new test result

**Type:** tooling · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-15) · **Blocked by:** none · **Roadmap:** H / 100005 · **Constitution:** MC-12.1, MC-12.3

## Problem

A diagnostic run lost USB and the next boot still held the log from the earlier successful run. The script searches the entire log for a digest and records a match or mismatch under the same field. A console line can resemble the expected marker. The identical volume can be run twice. A successful return to fastboot alone cannot establish that the requested log was obtained.

## Plan

Check the U-Boot block framing, its own volume line and the optional kernel block. Compare the digest of the ISO payload, not the file with its transfer header. Compare the received file with the previous one. Keep uncertain results for diagnosis without attributing them to the run. Keep a standalone fetch explicitly unbound. Finish the fastboot return even when collection fails.

## Acceptance criteria

- [ ] Host tests cover matching, stale, unchanged, truncated and misleading logs, a partial kernel ring, a standalone fetch and no log.
- [ ] A failed collection has a distinct exit status after the return check. Only a matching volume gets a run-bound log path.
- [ ] Replay retained files from the POCO without publishing their contents. Document what the comparison cannot establish.

## Related

- [100005-MOB-0031](100005-MOB-0031-poco-c40-log-over-usb.md)
- 100005-MOB-0050, the second-round diagnostic that lost USB
