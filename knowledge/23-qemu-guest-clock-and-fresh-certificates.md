# QEMU's guest clock and certificates made a moment ago

**Status:** verified on LEG9 on 2026-12-17, x86_64 and aarch64 under QEMU 8.2.2 (Debian `1:8.2.2+ds-0ubuntu1.18`). Found through round 245's gate (104000-PRX-0006). Each fact below holds for the configuration it names (MC-12.1).

## The finding

A MIND guest under QEMU takes its clock from the host's *local* time, unless the test asks for UTC. It treats that clock as UTC. On a host west of UTC, the guest's UTC therefore runs behind the real one by the host's offset. A certificate the host made a moment ago (notBefore = now, in UTC) is then *not yet valid* in the guest, and `tls` refuses it.

The chain, link by link:
- **The harness.** `VM.__init__` in `tests/qemu_smoke.py` defaults to `rtc="localtime"` and passes it to QEMU as `-rtc base={rtc}` (main at `d6e97ad46`).
- **QEMU.** `-rtc base=localtime` starts the emulated RTC at the host's local time, and `base=utc` starts it at UTC (QEMU's manual, option `-rtc`).
- **MIND.** The `rtc` service keeps UTC in the RTC and shows other zones only by the zone it holds (000-APP-0099, the comment beside the time-zone check in `tests/qemu_smoke.py`). So a local-time RTC is read as UTC.
- **The certificates.** The test CA in `tests/qemu_smoke.py` (`_certificates`) issues its leaf with `openssl … -days 2`. That sets notBefore to the host's current UTC.

## Evidence

| Configuration | What happened |
|---|---|
| Round 245's gate r245c, candidate `201084bd4436`, aarch64 network groups on pcu (UTC−7) | `proxy_check`'s https upstream: `502 … the host refused the connection, or its certificate`; the routes before it passed. KRN's report, `PRX/2026-12-17T0023Z-KRN-proxy-checks-https-upstream-fails-on-a-host-west-of-utc.md` on internal-dev-messages |
| The same groups rerun on x32 (UTC+3) | passed |
| LEG9 (host zone Europe/Moscow), `TZ=America/Denver tests/qemu_smoke.py --suites proxy`, x86_64, before the change | failed the same way; `tls` logged `CERTIFICATE NotValidYet { time: 1797441874, not_before: 1797467064 }`. The two times are 25190 s apart, about seven hours, Denver's offset in December |
| The same with `proxy_check`'s `VM(…, rtc="utc")`, x86_64 and aarch64 | passed |

The `tls` line reached the test's output only after 104000-PRX-0006 added `dmesg -s tls` to the assertion. Before that, the gate's report showed only the proxy's 502.

## What to do in a check

- **A check whose guest verifies certificates made at run time,** or compares its clock with the host's, starts its VM with `rtc="utc"`. On main at `d6e97ad46`, 52 `VM(…)` calls already do. `proxy_check` does too since `6fea3f119` (104000-PRX-0006, landed with KRN-0359's rewrite of it, 2026-12-17).
- **The other way out,** which KRN named and nobody has taken yet: start the test CA's certificates a day early. That would cover every user of the test CA at once. openssl 3.0's `x509 -req` has no start date, so it needs `openssl ca -startdate`.
- **A failure that names only a 502 or a refused handshake** should be checked against `tls`'s log first. `NotValidYet` or `Expired` with times hours apart points to this.

## Not established

- **East of UTC** (LEG9, x32), the guest runs ahead by the offset, so fresh certificates pass. A guess, not observed: there a leaf with less life left than the host's offset would look expired in the guest.
- **Boards** keep their own RTC or take time from NTP. Nothing here says anything about them.
