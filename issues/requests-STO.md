# Requests for the state and recovery track (STO), not numbered yet

**Owner:** state and recovery track · **Status:** open (one waiting, 2026-11-30; earlier, none waiting; numbered 2026-11-12: APP's domain's client with fewer rights than the caller's, for 312-APP-0134, became [312-STO-0049](../issues-done/312-STO-0049-a-domains-client-with-fewer-rights.done)); before, 2026-10-29: the note on the block store's `READY` in the aarch64 boot check is settled, since the check waits for it as [000-KRN-0067](../issues-done/000-KRN-0067-the-aarch64-boot-test-on-pcu.done) made it, and `tests/aarch64_smoke.py` saw it on 767c1208 (un-rizen, 2026-10-28); the `blocks check` timeout became [300-STO-0016](../issues-done/300-STO-0016-a-dag-walked-once.done), the collection check's wait [303-STO-0017](../issues-done/303-STO-0017-the-lease-waited-by-the-guests-clock.done), 2026-10-14; the list of the published names [300-STO-0018](../issues-done/300-STO-0018-the-names-listed.done), 2026-10-20)

The STO track numbers its own tasks (`NNN-STO-MMMM`), so requests from other tracks wait here. It turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.

## `blockstore` names the random source in use, not the instruction (from KRN, 2026-11-30, for 100000-KRN-0279)

**Where.** `blockstore/src/main.rs` prints `mind::random::SOURCE` in three lines:
- `[BLOCKSTORE] NO DOMAIN FOR PID … : NO …`;
- `THE COPY'S VOLUME KEY MADE FROM …`;
- `VOLUME KEY MADE FROM …` / `… WITHOUT …`.

**Why it is wrong now.**
- `SOURCE` is the processor's instruction, `RNDR` or `RDRAND`.
- Since 100000-KRN-0279 (`main` 14962a5638, round 193), `mind::random::fill` also takes the kernel's generator, which the loader's seed started. That is the case on the boards' A53s, which have no RNDR.
- There the key is made from that generator, but the line says `FROM RNDR`. A claim the log makes that is not so (MC-12.3).

**The ask.** Print `mind::random::source()` instead. It is one word: the instruction when the CPU has one, else `SEED`.
- `keystore`, `tls`, `ssh_service`, `sshd` and `wlan` already do (KRN and NET changed them in 0279).
- `bt_hci` (BLT) prints neither.

Nothing else changes: `available()` and `fill()` already cover both sources.

