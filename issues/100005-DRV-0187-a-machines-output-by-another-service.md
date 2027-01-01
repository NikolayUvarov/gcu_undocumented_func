# 100005-DRV-0187 — A machine whose sound another service plays: `audio_gw` gives it the output

**Type:** driver (`audio_gw`), interface (`audio.wit`) · **Owner:** `DRV` · **Priority:** P2 · **Status:** not started: a proposal (2026-12-31), sent to MOB · **Blocked by:** MOB's word on the form; a service that plays (100005-MOB-0103); for its badge and its start, KRN · **Main task:** [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Roadmap:** H / 100005 · **Constitution:** MC-1.5, MC-3.1, MC-12.3, MC-12.4

## Problem

On the POCO C40 sound goes through a DSP with its own firmware, a mailbox, a codec and an amplifier (MOB's 100005-MOB-0103). MOB asks how `audio_gw` is to reach them. If the gateway held them, every program that plays a sound would depend on that firmware, and the gateway on a driver of one phone.

The gateway already lets another service take its output: `bt_hci`, for a Bluetooth speaker, by `sink` and `sink-read` of `audio.wit` 1.3 ([700-DRV-0110](../issues-done/700-DRV-0110-a-bluetooth-sink-in-the-audio-gateway.done)). That has a bounded queue (128 KiB, 0.68 s), stop, mute and volume, and gives the output back when it is not read for 2 s. Read from the code, two things are missing for a machine's own output:

- **There is one place.** `sink-read` answers whoever carries the sink's badge. With the phone's speaker and a headset both there, each would read a part of the other's sound.
- **The volume needs a device.** With no codec and no USB sound the gateway keeps no levels: `levels` and `set-volume` answer `not-found`.

## Plan

1. `BADGE_OUTPUT`, a badge for the one service that is the machine's output. Its `sink(true)` makes it the gateway's device, below the Bluetooth sink and a USB device, which take its place and give it back, as they do with a codec. Refused where the machine has a codec of its own.
2. The levels of such a device are the gateway's: it scales the samples, as for USB.
3. Given back, or not read for 2 s: the queue is dropped, waiting players are answered, `device` says none, and the log says which.
4. A test client that takes the sound, falls silent, ends and comes back.

`audio.wit` becomes 1.5. The calls stay as they are; what is new is who may make them.

**Not here:** capture from such a service, and how long a sound takes to the speaker. Nobody has asked for either.

## Acceptance criteria

- [ ] MOB agrees to the form, or it is changed.
- [ ] On the host: the speaker, a headset and a USB device take the output and give it back in every order, and none reads another's sound.
- [ ] In QEMU, on a machine with no sound card: a player's bytes arrive at the test client in order; mute and volume act; a client that falls silent or ends leaves the players answered, and `device` says none.
- [ ] On the POCO C40: MOB's service plays through it (100005-MOB-0103).

## Related

[205-DRV-0165](205-DRV-0165-the-microphone-only-with-a-badge.md), [700-DRV-0110](../issues-done/700-DRV-0110-a-bluetooth-sink-in-the-audio-gateway.done)
