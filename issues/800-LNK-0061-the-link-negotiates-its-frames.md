# 800-LNK-0061 — The link negotiates its frames: a preamble byte, waits from the rate, frames up to 8 KiB (protocol 3)

**Type:** protocol, tool · **Owner:** `LNK` · **Priority:** P1 · **Status:** in progress (2026-12-17) · **Blocked by:** — · **Main task:** [800](800-mind-link.md) · **Constitution:** MC-12.1, MC-12.2, MC-12.3, MC-12.4, MC-12.7

**Asked by:** the maintainer, 2026-12-17, on [800-LNK-0060](../issues-done/800-LNK-0060-effector485-speed-and-frame-size.done)'s proposals: «да, делай как предложено A и B. Я бы еще и C сделал при передаче файлов - при помощи команд. А мы можем сделать поддержку версий протоколов, чтобы обе стороны согласовывали при передаче?»

## Problem

800-LNK-0060 measured the effector485 cable (two CH340 USB–RS-485 converters, LEG9's COM17 and the Orange Pi 4 Pro's `/dev/ttyUSB0`) and found:
- **A frame's first byte is lost above 460 800 bit/s.** The converters damage the first byte after an idle line, and that byte is the frame's leading zero. So the stock protocol got no answer at 921 600, 1 500 000 and 2 000 000 bit/s, and today's software runs only at 460 800 (37 KB/s).
- **A bench-only 0xFF before each frame** carried frames at every rate: 61 KB/s at 921 600, and 80 KB/s at 1 500 000 bit/s with a 30 ms first try.
- **A lost frame costs the default first try,** 220–290 ms, about 18 exchanges at 1 500 000 bit/s.
- **Each exchange costs about 4.3 ms beyond its bytes,** so 1 KiB frames pay it often: 25 % of an exchange at 921 600, 34 % at 1 500 000.

The maintainer's decision of 2026-12-17 (above):
- **A.** A preamble byte, 0xFF, before each frame, in every sender.
- **B.** A first try sized to the rate, `--timeout` kept as the override.
- **C.** Larger frames for file transfers, chosen per transfer by the command, up to a maximum both ends agree on.
- **Versions negotiated:** both ends agree, when they first talk, on the protocol version, the largest frame, the preamble and room for a window of frames in flight (0060's proposal D, not built now). Each uses the least both support.

## The compatibility exception (the maintainer's decision of 2026-12-17)

AGENTS.md, section 3, step 3: before the first release, no code keeps an older version of our own software, format or interface working. Here the maintainer asked for the versions to be negotiated: «А мы можем сделать поддержку версий протоколов, чтобы обе стороны согласовывали при передаче?»
- **Why it is needed:** the cable is the way back into machines that update at different times (the H5, the Zero 3, the MacBook Pro, the DEXP, the A733). A new `effector485` or `mindlink` that could not speak to a `link` not yet updated would lose that way back, which is a failure.
- **What is kept:** a new master or slave speaks protocol 1 to an end that does not negotiate. It then uses 1 KiB frames, today's waits at that line's rate, and after the hello no preamble.
- **The transition is explicit (MC-12.4):** the hello's version field says 3, an end of protocol 1 answers 1, and the new end then falls back.
- **When it goes:** each place of the fallback carries a one-line comment saying it goes once every machine runs a `link` of protocol 3.

## Plan

1. **`linkproto`:**
   - **Protocol 3:** the HELLO's version says 3; an end of 3 answers 3, or 1 to a master of 1. Then NEGOTIATE (channel 0, kind 4): version, flags (bit 0: the preamble), the largest payload, the window. Each end takes the least of both.
   - **A, the preamble:** 0xFF before a frame's leading zero.
     - The master sends it on its hello always (it does not know the other end yet), and after it only when both agreed.
     - A slave sends it only to a master of protocol 3 that agreed.
     - A receiver drops a run of one byte between zeros without counting it as a damaged frame: the preamble, whole or damaged.
   - **B, the waits:**
     - The first try is two exchanges of the largest agreed frame at the rate, with a margin.
     - The tries are as many as ride out 20 s of silence (800-LNK-0033), and at least 8.
     - Each try waits twice the one before, up to 4 s.
   - **C, frames up to 8 KiB:** `MAX_PAYLOAD` 8192. A put or get starts at the agreed largest chunk, halves it after an exchange sent again, and doubles it back after a run of clean ones (never below 1 KiB). Other answers fill up to the agreed largest.
2. **`link` (MIND Core):** its `Slave` in a static, since its buffers grow 8 times; the negotiation logged.
3. **`mindlink`, `effector485`:**
   - the waits from the rate after negotiation;
   - `--payload` up to 8192;
   - `mindlink hello` and effector485's hello say what was agreed;
   - effector485's bytes outside frames take no preamble for console text.
4. **Host tests:**
   - frames with the preamble;
   - a receiver fed stray and damaged first bytes;
   - the unchanged decoder of protocol 1 given the new frames;
   - negotiation new↔new and new↔old both ways;
   - the waits per rate;
   - large frames with damaged bytes.
5. **The QEMU suites** of the link (x86, aarch64).
6. **The bench, as 0060:** new↔new and new↔old at 460 800, 921 600, 1 500 000 and, if clean enough, 2 000 000 bit/s.
7. **Records:**
   - `docs/link/` (EN, RU) on protocol 3;
   - knowledge/20 updated with the new figures.

## Acceptance criteria

- [ ] Protocol 3 in `linkproto`, `link`, `mindlink` and `effector485`, documented in `docs/link/protocol.md` and its Russian version.
- [ ] Host tests pass: `linkproto`, `tools/mindlink` (the new ones among them).
- [ ] The QEMU link suites pass on x86 and aarch64.
- [ ] Bench: new↔new and new↔old put and get with equal hashes, per rate, with KB/s and the requests sent again.
- [ ] knowledge/20 and the `docs/link` pages give the new figures and options.

## Related

[800](800-mind-link.md), [800-LNK-0060](../issues-done/800-LNK-0060-effector485-speed-and-frame-size.done), [800-LNK-0033](800-LNK-0033-a-machine-busy-writing-its-disk-ends-no-put.md), [800-LNK-0026](800-LNK-0026-several-machines-on-one-line.md), [800-LNK-0039](800-LNK-0039-effector485-as-the-effector-agents-engine.md), [docs/link/protocol.md](../docs/link/protocol.md), [knowledge/20](../knowledge/20-effector485-line-speed.md).
