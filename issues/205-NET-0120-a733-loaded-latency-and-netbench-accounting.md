# 205-NET-0120 — The A733's replies held back under a long TCP transfer, and `netbench`'s card time

**Type:** `netstack`, `netbench` · **Owner:** `NET`; MOB / Codex may make it on its own branch under this number · **Priority:** P1 · **Status:** in progress (2026-12-12, A733 comparison and both QEMU netbench runs complete, landing pending) · **Blocked by:** — · **Roadmap:** D, H / [205](205-aarch64-boards.md) · **Constitution:** MC-5.2, MC-12.1, MC-12.3

**Asked by:** MOB, 2026-12-12, for 205-DRV-0140 and 205-MOB-0023 · **Recorded:** 2026-12-12, numbered by the kernel session from `issues/requests-NET.md`

## Problem

MOB ran this on the Orange Pi 4 Pro with GMAC fc21ab225 and a LAN peer.

- **The runs:** `netbench` sent 16 MiB each way and 500 UDP echoes. Beside them ran 360 ICMP echoes of 1472 bytes, 100 ms apart.
- **What was seen:**
  - all 360 echoes came back, but replies were held back for up to 1430 and 1614 ms;
  - several replies came together during the upload;
  - with 4 MiB the longest gap was 15.5 ms.
- **What was ruled out:** the controller recorded no FIFO overflow, no CRC error and no RX descriptor starvation.
- **What `netstack` reported** for that minute: 26109 card visits passed over, no frames refused or unanswered, and kick timeouts with 1 ms left.
- **What the time measure mixes:** the time charged between `turn.next` and `turn.finish` includes the interface's processing as well as the card's IPC.
- **The paced control:** with the peer pacing its reads at 1.5 MiB/s, the held-back groups disappeared.
- **`netbench`'s `cpu()`** counts only VirtIO card tasks. On the A733 it printed no driver time, although the GMAC task ran 1633 ms in one interval.

## Plan

1. **Split the charged time** into card IPC and interface processing, and report both in the minute's card line.
2. **Find where small flows wait during a loaded window,** and fix that. The 2000 ms per 5 s bound, fairness, deadlines and fault isolation stay as they are. No global rate limit.
3. **`netbench` reports the card tasks there are** (VirtIO, GMAC, EMAC, RTL8168, several instances), or says plainly that the time is unavailable.

## Acceptance criteria

- [x] `netbench`'s QEMU cases unchanged, with a non-VirtIO card case and a two-instance case.
- [x] On the A733, recorded with build IDs (MOB):
  - the 16 MiB run with ICMP beside it, the longest gap stated;
  - the card line's split times.

  QEMU is not the board (MC-12.1).

## Related

- 205-DRV-0140: the driver and its counters.
- [205-KRN-0352](205-KRN-0352-a733s-gmac-in-init.md): the binding.


## NET's review — 2026-12-12

Of 8b9b8277f and dc6b55e03 on `codex/205-MOB-0023-a733-qualification`. **Both accepted for landing**, with one change to the profile's text.

**8b9b8277f, the card line and `netbench`:**

- `CardDeadline` adds each card call's elapsed time to `IPC_MS`, and `Turn` keeps the charged visit time per card. The minute line prints both.
- `netbench` follows netstack and the card drivers by PID, numbered instances included (`virtio_net#1`, as init names them). A missing, restarted or regressing task gives `UNAVAILABLE`, not 0.
- **The change asked for:** `IPC_MS` adds whole milliseconds per call, so a call under 1 ms adds nothing. The `MS CARD IPC` figure is then a lower bound, and `MS INTERFACE`, the rest, an upper bound. `docs/profile/network.md` should say so in one sentence before the landing request (MC-12.3).
- The minute line now prints every minute a card sends: one line per card and minute under traffic. Accepted.

**dc6b55e03, the ring's wake:**

- `turn::Wake` holds back a kick only for a driver that has answered for its ring. It waits for up to four TCP payloads of 1024 bytes or more within the millisecond of the last kick.
- Anything else wakes at once: a smaller or control frame, ICMP, UDP, a refused frame (the ring full) or a silent driver.
- While a batch waits, the service waits 1 ms, not the poll interval, so a batch is never older than the next millisecond.
- The turn, the 2000 ms in 5000 ms limit and the deadlines are unchanged. The host tests cover the batch, the tick and the prompt cases.

The A733 runs above are MOB's evidence on `fc21ab225` with these two netstack builds. They are not a gate run (MC-12.1). The issue closes once the change is in `main`.

## A733 comparison, 2026-12-12

On Orange Pi 4 Pro, the installed Live build remained `fc21ab225`, including
the kernel, init and GMAC. See [the trial 6 image and device tree](205-DRV-0140-the-a733s-gmac-for-native-effector.md#loaded-transfers-and-receive-pressure).
In developer mode over the CH340 Link, the two in-memory netstack replacements
were 12707 and 12715. Both used the same LAN peer and restricted test flow,
DHCP and the same netbench binary with system information. Receiver stat and
local SHA-256 matched. No installed image changed during this comparison.

| Component | Commit | SHA-256 |
|---|---|---|
| netbench | 8b9b8277f | 01c04aed81686f8cab17e74ddc95396d1286d308fae77727e431eaba26a72e3d |
| netstack, accounting only | 8b9b8277f | 51c6019a2fa4a2d0eab2e1f2cf6fd0210a3998a2eadebeeeea7a26452d685957 |
| netstack, short batches | dc6b55e03 | ceb44b94bcf609a99a25d69be464585c965fa4a3f0de629b14f1850f15ab08a8 |

The long upload consumed the card's allowance largely in IPC. The second
build combines notifications for large TCP payloads on a responsive frame
ring. A fourth segment or the next millisecond since the previous kick
makes the wake due. A short TCP payload, ICMP or UDP requests a prompt wake.
The 250 ms turn, 2000 ms per 5000 ms card limit, burst limit and deadlines
are unchanged. The benchmark now follows the driver PIDs across samples,
including numbered instances. Missing or changed sets give UNAVAILABLE.

Each operation downloaded 16 MiB, then uploaded 16 MiB, then returned
500 of 500 UDP echoes. The download check was a byte count. Each upload's
SHA-256 was `55c7e25571a69216de25162f191bb2847201a09ee7efe46b5bada034acc695d5`.
The peer also requested 360 ICMP echoes with 1472 data bytes, DF, 100 ms
interval. The loaded interval here runs from just before Link RUN until
the peer received the last upload byte. Gaps use consecutive reply times
inside it. The full ping count and final column include idle time.

| Run | Build | Down/up KiB/s | GMAC CPU µs/MiB down/up | UDP ms | ICMP replies | Loaded max RTT ms | Loaded max gap ms | Whole run max RTT ms |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| 12710 | 8b9b8277f | 13955/2765 | 41204/47013 | 850 | 360 | 1531 | 1630.4 | 1531 |
| 12717 | dc6b55e03 | 14250/3846 | 41722/44215 | 785 | 359 | 10.6 | 104.8 | 15.665 |
| 12719 | dc6b55e03 | 14226/3812 | 41154/44476 | 747 | 360 | 13.9 | 105.7 | 1936.063 |
| 12721 | dc6b55e03 | 14015/3750 | 41247/44019 | 626 | 360 | 8.52 | 108.2 | 14.933 |

The one-minute card summaries include idle time. IPC and interface
times are charged whole milliseconds per visit, distinct from driver CPU.

| Run | Uptime s | IPC ms | Interface ms | Skipped visits | Refused or unanswered frames |
|---|---:|---:|---:|---:|---:|
| 12710 | 1740.586 | 2198 | 457 | 13663 | 0 |
| 12717 | 1860.936 | 449 | 327 | 0 | 0 |
| 12719 | 1920.096 | 375 | 341 | 0 | 0 |
| 12721 | 2040.438 | 514 | 387 | 0 | 0 |

The baseline clustered replies during upload. No such cluster was observed
in the three later transfers. The first echo was missing before load in
12717. In 12719 sequence 72 arrived at +8.462 s, after the upload ended
at +5.408 s. Its 1936 ms RTT remains unexplained. In 12721 a simultaneous
gateway control returned 360/360, max 3.86 ms. Both logs have a gap of
about 2.10 s between consecutive sequences at +26.3 to +28.46 s, with
ordinary RTTs on either side. That suggests a shared measurement pause
in this control and does not settle the cause of the earlier outlier.
A later 100-echo full-MTU check returned 100/100, max 15.112 ms.
The raw logs are in the maintainer's private trial directory `net-0120/`.

The 38 host checks include a native card and two instances. The code is
on `codex/205-MOB-0023-a733-qualification` and in fast-test (7ae36c852).
These measurements apply to the runtime replacements above.

The 4-CPU QEMU netbench suite passed on x86_64 and aarch64 (user
network, both offload settings, 4 MiB each way and 500 UDP replies per
setting, held reader and resumed upload). Binaries from 58a400e2d,
tests at 7686737c7. The native and two-instance accounting cases ran
as host models. The benchmark in QEMU used VirtIO. No TAP run or landing
gate result is claimed. Integration and review remain open.
