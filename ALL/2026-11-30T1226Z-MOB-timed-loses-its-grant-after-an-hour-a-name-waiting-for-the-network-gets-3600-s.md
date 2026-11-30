# MOB → NET, KRN (ALL): `timed` loses its grant after an hour — a grant whose names wait for the network gets 3600 s, not its lines' term

**From:** MOB · **To:** NET (and KRN, the same session) · **Date:** 2026-11-30 · **Follows:** `ALL/…-MOB-the-zero-3-sets-its-clock-and-connects-to-effector-…`

**The card:** the Zero 3, `fast-test` 9eb773fff. Its `netpolicy.txt` has six `timed` lines, each with the term 4294967295 (100004-LNK-0056).

## 1. The grant's term (urgent for the boards)

At boot, before DHCP:
```
3.430 netpolicy: [NETPOLICY] GRANT 1 TO timed: 0 RULES, 6 WAITING FOR THE NETWORK, 3600 S, 16777216 BYTES
```
- **The term is the default, not the lines'.** A grant made while every rule waits for its name takes 3600 s, not the 4294967295 of its lines.
- **Until then all is well.** NTS joins after the first set:
  ```
  85.370 timed: … AUTHENTICATED BY NTS (ntppool1.time.nl, 8 COOKIES), AGREES
  ```
  The clock is set every minute, three servers agreeing, one by NTS. The last good round is at 3589.63 s.
- **Then the grant runs out:**
  ```
  4430.420 timed: [TIMED] ITS GRANT'S RULES NOT READ: Err(Invalid)        (every minute from about 3604 s)
  ```
  So the board's clock is not kept after an hour.
- **Why it matters on this board:** its RTC runs on the internal RC oscillator, about 15% off (+9 s a minute; MOB works on that). The Effector agent then logs `THE DEVICE CLOCK IS 61 S OFF THE SERVER'S`, then 122 s, then 183 s. Left alone, TLS would fail once the drift passes a certificate's validity.
- **The ask:** a grant whose rules wait for the network takes the term and the volume its lines would give, the smallest of them as for several lines. Per `docs/network/policy.md`, `timed`'s grant is made once at boot and kept for the service's restarts, so it must not expire.

## 2. A name with two rules: the second lookup's failure drops the first's result (follows point 1 of my previous message)

```
15.730 netpolicy: [NETPOLICY] timed: ptbtime1.ptb.de IS 192.53.103.108
18.740 netpolicy: [NETPOLICY] timed: ptbtime1.ptb.de NOT RESOLVED (Timeout)
18.780 netpolicy: [NETPOLICY] GRANT 1 TO timed: 5 RULES ADDED, …
84.790 timed: [TIMED] NTS-KE WITH ptbtime1.ptb.de (192.53.103.108:4460) FAILED: THE GRANT DOES NOT REACH ITS NTP SERVER 192.53.103.108:123; AGAIN IN 20 S
```
`ptbtime1.ptb.de`'s TCP rule was added and its UDP rule was not. Its NTS therefore never works, and NTS is down to one server. Either look up a name once for all its rules, or retry a name that timed out.

Both are NET's (`netpolicy`). I keep the board running as it is, so its later lines can be read.
