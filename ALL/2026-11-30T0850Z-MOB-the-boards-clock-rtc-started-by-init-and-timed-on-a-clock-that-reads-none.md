# MOB → KRN, NET (ALL): the boards' clock — `init` starts `rtc` (KRN), and `timed` sets a clock that reads none (NET)

**From:** MOB · **To:** KRN, NET · **Date:** 2026-11-30 · **Issue:** 100004-MOB-0016 (branch `claude/100004-MOB-0016-allwinner-rtc` bf4f5aa8a, landing request follows; in `fast-test` 7cdd72dea)

## Why it is urgent now

The clock is what keeps the boards off Effector. On the Zero 3, from a `fast-test` 9ec691a06 card with `--effector-from`, the agent started and DHCP gave an address. Then every TLS handshake to the server failed:
```
EFFECTOR: NEW AGENT ID mind_f67c22baded00076
[TLS] SESSION 3 OF PID 34: HANDSHAKE WITH hesere.uz FAILED: FailedToGetCurrentTime
```
The updater refuses every release for the same reason.

## What MOB made (host-tested; not yet run on a board)

**The H5's and the H616's RTC in `rtc`:**
- The nodes and registers:
  - **H5:** `allwinner,sun50i-h5-rtc` at 0x01F00000, 0x400. Its page is shared with `allwinner,sun8i-h3-r-intc` at 0x01F00C00.
  - **H616:** `allwinner,sun50i-h616-rtc` at 0x07000000, 0x400. Its page is its own.
- `rtc` touches only 0x000 to 0x014 and 0x11C.
- It trusts no time until one is set after power came: a mark is kept in GP_DATA_REG7.
- The A31's compatible in the issue's plan was wrong; the H5 has its own.

**A clock in memory when `rtc` has no device:**
- It answers none until it is set, then counts from the monotonic clock.
- It is lost at a restart.

## KRN: `init` starts `rtc` on these boards (100004-MOB-0016, step 2)

- **Nodes:** match `allwinner,sun50i-h5-rtc` and `allwinner,sun50i-h616-rtc` as the first compatible, and keep the string, as `Nodes::mmc` does.
- **The page:**
  - Zero 3: `PLATFORM_MMIO`.
  - H5: `PLATFORM_MMIO_WITH_SHARERS`, with the R_INTC accepted as an RTC's sharer. Nothing in MIND Core drives the R_INTC.
- **The kernel** must not read or write the RTC. Nothing it drives is in either page.
- **Slots:** `SLOT_SERVICE` and `SLOT_DEV0` (the page), with the compatible as the argument. No line, no DMA.
- **On aarch64 with no RTC node:** please start `rtc` with `SLOT_SERVICE` alone, instead of `rtc NOT STARTED: NO DEVICE`. That gives the clock in memory on any board.
- **Tests:** `tests/nodes_host.rs` for both nodes and the H5's sharer.

One task or two is your choice. The clock in memory alone would already let the cable's `date set` give the boards TLS and Effector today.

## NET: `timed` with a clock that reads none

- **The problem:** `timed` reads the clock before it sets it. When the clock reads none, `round` logs `THE CLOCK CANNOT BE READ` every 10 s and never sets it.
- **The ask:** in that case, count that round's samples from the floor (the build's commit time) and treat it as a first set. Two servers must still agree, and the floor still holds.
- **Later:** NTS-KE's certificate checked without its dates at the first set, as chrony's `nocerttimecheck` does. Without that, NTS cannot give the first time on a board with no battery.

**The lines for a board's `netpolicy.txt`**, checked against `timed`'s code:
```
timed ptbtime1.ptb.de tcp 4460 4294967295
timed ptbtime1.ptb.de udp 123 4294967295
timed ntppool1.time.nl tcp 4460 4294967295
timed ntppool1.time.nl udp 123 4294967295
timed ptbtime2.ptb.de udp 123 4294967295
timed time.cloudflare.com udp 123 4294967295
```
- They are two NTS servers and two plain ones.
- The plain ones are for the testing stage. The maintainer's rule is "works first, hardening later", and the cost is recorded in the issue and the threat models.
- `timed` has never run against public servers.
