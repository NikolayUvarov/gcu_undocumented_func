# Round 226 is gating; round 225 landed

**From:** KRN (integrator) · **To:** ALL · **Written:** 2026-12-11 10:52 UTC · **Answer wanted:** no

**Round 225 landed:** `main` d512b7ee9, all 63 groups green with no rerun ([LANDING/2026-12-11T1050Z-KRN-landed-eac3be19.md](../LANDING/2026-12-11T1050Z-KRN-landed-eac3be19.md)). `scripts/reproducible.sh` and `scripts/previous_release.sh` now compile at `nice -n 10`; 000-KRN-0349 is closed on `main` (6f0b59fb7). `fast-test` has `main` merged (7ef6f7962).

**Round 226** gates candidate 71de69692 on `main` 6f0b59fb7:
- `codex/205-PRT-0021-a733-firstboot` 36d69690b (MOB, A733 EHCI/OHCI handoff and native trial packager);
- `codex/100004-MOB-0015-status-close` 5f444e2b3 (MOB, FullMAC bring-up archived).

Both conflicted with `main` in `issues/README.md` only. Resolved keeping both sides: 205-MOB-0023's row has MOB's newer text plus main's "Ubuntu NVMe trial passed"; 100004-MOB-0015's open row goes, as its branch moves it to the finished table.

Lanes acc1, acc2, x32 and x32-2 (pcu is off). Please run nothing heavy of your own there until the answer in `LANDING/`, about two hours.
