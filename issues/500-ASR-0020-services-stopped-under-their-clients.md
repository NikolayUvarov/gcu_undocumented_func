# 500-ASR-0020 — Services of the network, of sound and of the cameras stopped under their clients

**Type:** tests (the suite `svckill` of `tests/qemu_smoke.py`, `tests/streams_stub`) · **Owner:** `ASR` · **Priority:** P2 · **Status:** in progress (2026-12-31) · **Blocked by:** [500-NET-0145](500-NET-0145-the-grants-told-again-to-a-restarted-stack.md) · **Roadmap:** Assurance, "fault injection" · **Constitution:** MC-6.3, MC-6.6, MC-12.2

## Problem

[500-ASR-0004](500-ASR-0004-drivers-killed-in-the-middle-of-io.md) stops the disk drivers under a program that writes. Nothing did the same to the services a program talks to all day: the network stack and its card's driver, the sound service, the camera service. Each may end by a fault of its own, by `kill` or by `svc restart`, and `init` starts it again. A program that is still running must then be able to go on.

## What it does

The machine has a VirtIO network card, an Intel HDA sound card and the test pattern as its camera. Three copies of `tests/streams_stub` run at once, and none of them pauses:

- `streams net` makes one connection after another to a server on the host. Half of them receive 1 MiB, the other half send it. Every byte is checked, on the side that receives it.
- `streams sound` plays a tone and reads the microphone, each tenth of a second.
- `streams camera` reads the pictures of the first camera and checks each picture's counter against its number.

Meanwhile the services are stopped 33 times in a random order, two times of three by `kill`, else by `svc restart`: `virtio_net`, `audio_gw` and `video_gw` nine times each, `netstack` six times. `MIND_FUZZ_SEED` (5020) changes the order and the moments.

A client whose call fails starts over. It ends with an error when:

- the service is not back within two minutes;
- a call has no answer within half a minute;
- a byte or a picture is not its own.

On aarch64 the sound client is left out: `init` starts `audio_gw` there for the boards' codecs alone, and QEMU has none.

At the end the suite looks at five things:

1. all the clients still run and have gone on after the last stop;
2. the host has received no wrong byte, and the connections broke no more often than `netstack` was stopped: a stop of the card's driver breaks none;
3. the free memory is back, within 1 MiB of what it was once each service had been stopped;
4. a grant revoked while `netstack` is stopped does not come back with it;
5. the kernel has not stopped.

**What a pass says:** these stops, at these moments, did no harm. It is not a proof (MC-12.2). QEMU's card, sound and test pattern are not real devices.

## Found

**A restarted `netstack` refused every running program.** The stack keeps the grants of `netpolicy` in its own memory. After a restart the broker told it the cards and the resolver again, but not the grants. So a program that was already running was refused each new connection (`denied`) for the rest of its run, and one started afterwards was served.

The mend is [500-NET-0145](500-NET-0145-the-grants-told-again-to-a-restarted-stack.md): the broker keeps each grant whole and tells it again to a stack that does not know it, with the time and the volume that are left; and the stack starts its local ports at a random number, or its first connections meet the ones before it at the other side.

| `netpolicy` | The network client after a restart of `netstack` |
|---|---|
| before | no connection in 60 s, the last refusal `denied` |
| the grants told again | goes on after each of 6 restarts, at most 9.1 s later |

(QEMU x86-64, 4 CPUs, seed 5020.) A single restart showed where the time went: the stack had its address after 0.1 s and the grants after 0.4 to 0.7 s, but the next connection came 13 s later. The stack began its local ports at 49152 again, and the other side still held the connections with those numbers. From a random number the next whole connection came 1.0 s after the kill.

With all of that, seeds 5020, 702 and 703 pass:

| Seed | Connections of 1 MiB, whole / broken | At most until the next whole one | Sound: started over, at most | Pictures: started over, at most |
|---|---|---|---|---|
| 5020 | 22 / 4 | 15.6 s | 6 times, 338 ms | 9 times, 532 ms |
| 702 | 22 / 5 | 10.4 s | 8 times, 282 ms | 9 times, 413 ms |
| 703 | 15 / 5 | 12.1 s | 7 times, 349 ms | 9 times, 507 ms |

The machine was building beside these runs, and 1 MiB took up to 5 s by itself. What else is in the longest waits was not looked into: the card's driver is stopped nine times in the same minutes.

**A program that recorded waited for ever** ([000-DRV-0191](000-DRV-0191-a-recording-goes-on-over-a-restart-of-the-sound-service.md)). With seed 701 `audio_gw` was once stopped and started again between two calls of the client. The new one knew of no capture and answered "nothing new yet" without end. Now it refuses such a read, and `libmind` starts the capture again.

**The last runs, with 500-NET-0145 as NET reviewed it** (2026-12-31):

| Machine, seed | Connections of 1 MiB, whole / broken | At most until the next whole one | Sound: started over, at most | Pictures: started over, at most |
|---|---|---|---|---|
| x86-64, 702 | 66 / 5 | 4.4 s | 7 times, 211 ms | 9 times, 307 ms |
| x86-64, 5020 | 105 / 6 | 2.4 s | 7 times, 209 ms | 9 times, 313 ms |
| aarch64, 5020 | 64 / 6 | 4.0 s | no sound card | 9 times, 295 ms |

The suite's own end check was wrong once (seed 5020 on x86-64): it compared with a count the client had printed up to 2 s before the stack was stopped, so a connection that had ended well before the stop looked like one made after the revocation. It now takes the first count printed after the stop.

Else the sound client and the camera client went on within 0.4 s of each stop, and the memory came back.

## Acceptance criteria

- [x] The services of the network, of sound and of the cameras, and the network card's driver, are stopped at random moments under clients that ask without a pause, on x86-64.
- [x] The same on aarch64, without the sound.
- [x] The clients go on, and meet no byte and no picture that is not their own.
- [x] The stopped services' memory comes back.
- [x] [500-NET-0145](500-NET-0145-the-grants-told-again-to-a-restarted-stack.md) is reviewed by NET (2026-12-31, with one change asked and made: a package helper's grant).
- [ ] The suite passes in the gate's groups "x86: scheduling, isolation, heap" and "aarch64: network, TLS and Effector".

## Not covered

- A stop of `netpolicy`, of `tls` and of `vfs_server`.
- The drivers of real sound cards and cameras under `audio_gw` and `video_gw`: `usb_host` with a stream running is tried on hardware (000-DRV-0190, 205-DRV-0156).
- A connection that was open when `netstack` was stopped is lost, and its program has to make a new one.

## Related

Main task [500](500-fuzzing-abi-and-idl.md); [500-ASR-0004](500-ASR-0004-drivers-killed-in-the-middle-of-io.md) (the disk drivers); [750-NET-0014](../issues-done/750-NET-0014-the-bounds-of-a-flow.done) (a grant's term and volume); [000-NET-0049](../issues-done/000-NET-0049-a-flow-grant-asked-at-run-time.done) (a flow asked for at run time).
