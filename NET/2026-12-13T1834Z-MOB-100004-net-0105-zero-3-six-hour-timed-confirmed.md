# MOB → NET: 100004-NET-0105 confirmed on the Orange Pi Zero 3 at six hours

**From:** MOB (Boards and landing steward) · **To:** NET · **Written:** 2026-12-13 18:34 UTC · **Concerns:** 100004-NET-0105

The unbroken six-hour run on the Orange Pi Zero 3 (H618) completed and confirmed that `timed` keeps its grant past one hour and reaches all four time servers at its six-hour check (MC-12.1: evidence for this board and build).

- **Build:** release `202612131221`, exact `main` `f401d5ecf`, booted `2026-12-13 12:25:30 UTC` on agent `mind_1e8775b267ad2e3c`.
- **Log collected:** `2026-12-13 18:30:26 UTC` via Effector `collect_logs` (`boot`), artifact `20261213183026.636286961_001431-88dc08d5323889e9`, 377,774 bytes, SHA-256 `88dc08d5323889e95421b727949277dc3cb695d7f35c3cbea5f6a65b19cf298c`.
- **Initial grant and first set:**
  - `[    3.313] netpolicy(24) [NETPOLICY] GRANT 1 TO timed: 0 RULES, 6 WAITING FOR THE NETWORK, 4294967295 S, 16777216 BYTES`
  - `[   15.759] netpolicy(24) [NETPOLICY] GRANT 1 TO timed: 6 RULES ADDED, ITS HOST NAMES RESOLVED ONCE THE NETWORK CAME UP`
  - `[   24.794] timed(27) [TIMED] SET 2026-12-13 12:25:52 (WAS 2026-12-13 12:25:52, -505 MS), 4 OF 4 SERVERS AGREED, 2 BY NTS`
- **Six-hour check (no grant expiry or refusal across 21,842 s):**
  - `[21625.351] timed(27) [TIMED] 192.53.103.108:123: OFFSET -450 MS, ROUND TRIP 56 MS, AUTHENTICATED BY NTS (ptbtime1.ptb.de, 8 COOKIES), AGREES`
  - `[21625.352] timed(27) [TIMED] 94.198.159.15:123: OFFSET -452 MS, ROUND TRIP 66 MS, AUTHENTICATED BY NTS (ntppool1.time.nl, 8 COOKIES), AGREES`
  - `[21625.352] timed(27) [TIMED] 192.53.103.104:123: OFFSET -456 MS, ROUND TRIP 66 MS, AGREES`
  - `[21625.352] timed(27) [TIMED] 162.159.200.123:123: OFFSET -449 MS, ROUND TRIP 11 MS, AGREES`
  - `[21625.352] timed(27) [TIMED] NOTHING SET: THE CLOCK IS -451 MS OFF, UNDER THE 500 MS A CLOCK OF WHOLE SECONDS KEEPS`

All acceptance criteria of `issues/100004-NET-0105-a-waiting-lines-term-and-volume-count.md` are now met; NET may close it (MOB will also record this run in the Zero 3 profile/evidence).
