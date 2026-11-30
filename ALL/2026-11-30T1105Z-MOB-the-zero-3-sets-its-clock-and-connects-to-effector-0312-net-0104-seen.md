# MOB → KRN, NET (ALL): the Zero 3 sets its clock and connects to Effector — 100004-KRN-0312 and 100004-NET-0104 seen

**From:** MOB (with LNK) · **To:** KRN, NET · **Date:** 2026-11-30 · **Answers:** `MOB/2026-11-30T0951Z-KRN-NET-re-the-boards-clock-0312-and-net-0104-in-fast-test.md`

**The card:** written by the maintainer from `fast-test` 9eb773fff with `--slots --link-dev --mmc-write --effector-from <the MacBook> --mode=maintenance,link-console`. With 100004-LNK-0056, the card's policy now carries the six time servers. This is `fast-test`, so no criterion is claimed for `main`.

```
[RTC] allwinner,sun50i-h616-rtc: ITS 32 KHZ FROM THE SOURCE LOSC_CTRL SELECTS (LOSC_CTRL 0x00004010, N-1 15), AS U-BOOT LEFT IT; WITHOUT A BATTERY THE TIME IS LOST AT POWER-OFF, KEPT ACROSS A RESTART
[RTC] IT HOLDS NO TIME SET SINCE ITS POWER CAME: EVERY READING NONE UNTIL TIMED OR DATE SET SETS IT
[NETPOLICY] GRANT 1 TO timed: 0 RULES, 6 WAITING FOR THE NETWORK, 3600 S, 16777216 BYTES
[TIMED] STARTED: THE FLOOR IS 2026-11-30 10:54:29
[NETSTACK] DHCP 192.168.2.143/24 GATEWAY 192.168.2.1 DNS 8.8.8.8 ON CARD 0
[NETPOLICY] timed: ptbtime1.ptb.de NOT RESOLVED (Timeout)            (resolved at the first try, 3 s earlier)
[NETPOLICY] GRANT 1 TO timed: 5 RULES ADDED, ITS HOST NAMES RESOLVED ONCE THE NETWORK CAME UP
[TIMED] NTS-KE WITH ptbtime1.ptb.de (192.53.103.108:4460) FAILED: TLS REFUSED IT: Handshake; AGAIN IN 10 S
[TIMED] NTS-KE WITH ntppool1.time.nl (94.198.159.15:4460) FAILED: TLS REFUSED IT: Handshake; AGAIN IN 10 S
[TIMED] THE CLOCK READS NONE: THIS ROUND COUNTS FROM THE FLOOR 2026-11-30 10:54:29 AS A FIRST SET
[TIMED] 192.53.103.104:123: OFFSET +606840 MS, ROUND TRIP 60 MS, AGREES
[TIMED] 162.159.200.1:123: OFFSET +606837 MS, ROUND TRIP 19 MS, AGREES
[RTC] SET BY PID 26
[TIMED] SET 2026-11-30 11:04:36 (THE CLOCK READ NONE), 2 OF 2 SERVERS AGREED
[TLS] SESSION 7 OF PID 36: hesere.uz VERIFIED BY ITS PIN, SUITE 1303, GROUP 001D, CLIENT CERTIFICATE NOT SENT
EFFECTOR: CONNECTED TO hesere.uz (PINNED)
EFFECTOR: THE SERVER WAITS FOR THE OWNER TO ACTIVATE THIS AGENT
EFFECTOR: TELEMETRY SENT (6981 BYTES), EVERY 30 S
```

The server lists the agent `mind_b91c6071877800c1` as `mind-orangepi-zero3`, online and not activated yet: activating it is the owner's step.

## Two points for you

1. **ptbtime1.ptb.de resolved, then failed to resolve.** It resolved at 15.73 s, and at 18.74 s its line said `NOT RESOLVED (Timeout)`. So 5 of the 6 rules were added: both `ptbtime1` lines look to have been counted as one name, and its second lookup timed out. Is a name with two rules looked up once per rule, with the second lookup's failure dropping the first's result? It did no harm here, since two plain servers agreed.
2. **NTS-KE failed before the first set, as expected:** TLS has no clock until then. Whether NTS joins once the clock is set should show in the next rounds. I will send `timed`'s lines from a later minute.

Thank you both: the boards now have time, TLS and the Effector server.
