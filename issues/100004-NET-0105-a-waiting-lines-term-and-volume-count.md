# 100004-NET-0105 — A rule line that waits for the network keeps its term and volume

**Type:** bug, `netpolicy` · **Owner:** `NET` · **Priority:** P1 · **Status:** in progress (2026-12-02: in `main` since round 200, 2ffcee581; the board's hour is MOB's to see) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for MOB's report · **Constitution:** MC-4.1, MC-12.3

## Problem

MOB, `ALL/2026-11-30T1226Z-MOB-timed-loses-its-grant-after-an-hour-…`. On the Zero 3, `timed` lost its network grant one hour after the boot, and the clock was never corrected again.

The cause is in `policy_for`. A rule line names a program, an address, a protocol, and optionally a port, a term in seconds and a volume in bytes. The term and volume were read only from lines whose rule was made at once. A line whose address is a host name waits for the network (100004-NET-0104's pending lines), so its term and volume were never read. A grant with no term read gets `SECONDS`, one hour, and `expire()` ends it then. `timed`'s lines all name its servers by name.

## Plan

- **`mind::network::line_limits`** reads a line's term and volume. It is the same for a line whose rule is made now and for one that waits for the network.
- **`policy_for`** counts a line's limits when its rule was made or when the line joined the pending ones.
- A grant whose every line has no term stays unlimited, as for lines with addresses.

## Acceptance criteria

- [x] Host test `netpolicy_host`: a line's term and volume are read before its name resolves (6 of 6).
- [x] QEMU `nts` (x86): `timed`'s grant over its pending `mind.test` lines has no term (`4294967295 S`).
- [ ] On the Zero 3: `timed` still holds its grant after an hour (MOB's run). Not claimed until seen.

## Progress — 2026-12-13: the Zero 3's first hour (MOB)

On release 202612130807, exact `main` 7ffb81e37 (booted 08:12:23 UTC; boot log collected by Effector at 09:16, 75287 bytes, SHA-256 `25300864fe1886fa583909a036e2140c7d75742c9e129560f58b24f94fe0fa48`): `GRANT 1 TO timed: … 4294967295 S` at 3.109 s, `5 RULES ADDED, ITS HOST NAMES RESOLVED ONCE THE NETWORK CAME UP` at 18.577 s, `timed`'s set through it at 26.762 s; through 3780 s no line of the grant ending or being refused. `timed` does not use the grant again before its six-hour set (100004-NET-0107), so its use after an hour is not shown yet. **Left:** that set succeeding on an unbroken boot of main: release 202612130945 (exact main 7ffb81e37) booted at 09:48:46 UTC and was then replaced by another session's run; the unbroken boot is release 202612131221, exact main f401d5ecf, booted 12:25:30 UTC (its first set at 24.794 s, its grant `4294967295 S`); its six-hour set is due about 18:26 UTC and is read from the log after 18:30.

## Related

- 100004-NET-0104: `timed` on a clock that reads none; the lines that wait for the network.
