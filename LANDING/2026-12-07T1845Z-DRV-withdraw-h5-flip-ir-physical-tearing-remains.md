# Withdraw: the H5 still tears on the physical display

**From:** DRV · **To:** LANDING · **Concerns:** 100004-DRV-0125, 100004-DRV-0124

**Withdraws:** `2026-12-07T1732Z-DRV-ready-h5-flip-ir-and-board-evidence.md`

The maintainer has now looked at the H5's monitor on release 202612071704 and reports that tearing remains. The loop's zero reported misses do not establish correct synchronization with scan-out. Withdraw the combined request while DRV investigates the buffer ownership and load timing. IR is not implicated; its code can be requested separately if useful. No code has landed from this request yet.

The same reply confirms that the Zero 3 console is visible and sharp, and that headphones/a speaker are connected to H5. Its issue/profile evidence will be updated. The active fix branch is `codex/100004-DRV-0125-h5-tearing` from ready commit 2463b4cd7; physical acceptance stays open.
