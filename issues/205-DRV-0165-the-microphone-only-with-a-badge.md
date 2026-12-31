# 205-DRV-0165 — The microphone only for a client with the capture badge

**Type:** driver, interface · **Owner:** `DRV` · **Priority:** P1 · **Status:** in work (2026-12-30) · **Blocked by:** [205-KRN-0429](205-KRN-0429-the-microphone-lent-like-the-camera-and-its-mark.md) (the grants, and `display.wit` 1.8 for the mark); the two land together · **Roadmap:** H / 205 · **Constitution:** MC-3.1, MC-11.4, MC-12.3, MC-12.4

**Asked by:** APP, 2026-12-21, for [205-APP-0196](../issues-done/205-APP-0196-the-recorders-media-path.done) (formerly a section of [requests-DRV.md](requests-DRV.md))

## Problem

Every program holds `audio_gw`'s client, the loader's standard grant in `SLOT_AUDIO`. In `audio.wit` 1.3 any client may capture, so a program hears the room without asking and without a mark.

## Plan

1. **`audio.wit` 1.4:** `BADGE_CAPTURE` (4). `record-start`, `record-stop` and `record-read` answer `rights` for a client without it, with or without a device. Playback, tones, levels as read and the overflow count stay open to all.
2. **The audio badges are bits.** The shell needs two rights in one slot: the levels' (1) and the capture's (4). `audio_gw` now tests the bit, not the whole badge.
3. **One check for every back end.** It is made before the request reaches a device, so HD Audio, AC'97, USB Audio and the H5's and A733's codecs cannot differ.
4. **An owner that ended keeps no microphone.** Its capture is closed within 500 ms. Before, `audio_gw` looked at the owner only when another program called it, so a killed recorder's capture could run on.
5. **The mark's heartbeat:** `display.wit` 1.8 `microphone` while a capture has an owner: before the next request is served, so before a program reads any sound, then every 500 ms. A compositor that does not answer holds the gateway for 100 ms at most, less than the 341 ms of the capture's DMA ring. Without a compositor the slot is empty, and nothing waits.

## Acceptance criteria

- [ ] A program with the loader's plain client gets `rights` for all three calls in QEMU, on x86 and aarch64, and still plays (`tests/levels_stub`, the `audio` suite).
- [ ] With KRN's grants, `hear`, `listen`, `rec`, `camera -a`, `wm`'s meter and the shell's `voice` record as before.
- [ ] A recorder that is killed leaves no open capture 1 s later, with no other program calling.
- [ ] The mark is called for while a capture is open and not after (205-KRN-0429's criterion 2 reads the screen).
- [ ] On a real machine: HD Audio and the H5's codec refuse an unbadged `record-start`.

## Progress

**2026-12-30.** Points 1 to 5 are written, over KRN's mark (ecd908f48). The `audio` suite reads the compositor's lines about the mark once KRN's grants let a program record. Not landed alone: without 205-KRN-0429's grants every recorder would be refused.

## Related

- [205-KRN-0429](205-KRN-0429-the-microphone-lent-like-the-camera-and-its-mark.md): the request flag, the shell's lending, the mark.
- [000-KRN-0118](000-KRN-0118-the-shells-audio-client-may-change-the-levels.md), 700-DRV-0110: the badges before this one.
- [205-DRV-0164](205-DRV-0164-a-capture-waits-for-its-reader.md): the capture's buffers, on which this branch is built.
