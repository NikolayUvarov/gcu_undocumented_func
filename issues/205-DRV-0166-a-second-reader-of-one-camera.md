# 205-DRV-0166 — A second program reads a camera that another has open

**Type:** driver, interface · **Owner:** `DRV` · **Priority:** P2 · **Status:** in work (2026-12-30) · **Blocked by:** — · **Roadmap:** H / 205 · **Constitution:** MC-11.4, MC-12.1, MC-12.3, MC-12.4

**Asked by:** APP, 2026-12-16, for step 3 of [205-APP-0195](205-APP-0195-the-native-recorders-integration-checks.md) (formerly a section of [requests-DRV.md](requests-DRV.md))

## Problem

A recorder's writer and its preview may be two programs. In `video.wit` 1.2 a camera has one reader, its owner: a second `open` is `busy`. An owner could only relay the frames itself, through pages it lends.

## Decision

APP offered two forms: a follower, or stream handles that the owner hands over. **A follower was chosen.** It needs nothing of the owner, so a preview can start and end at any moment beside a recorder that knows nothing of it. A handle would need the two programs to find each other first.

Whoever may follow holds the gateway's client already, which the shell lends for `REQUEST_CAMERA`. With it a program may open any free camera, so following gives no new right. The gateway's log names each follower and the owner it follows. The camera mark is lit as before.

## Plan

1. **`video.wit` 1.3, `follow(camera)`:** answers the size, the rate and the mode of the stream. Then `read`, `frame`, `opened` and `close` are the follower's own.
2. **One frame for all readers.** The gateway keeps the frame it made last. A reader that has not seen it gets it at once, another makes the next one. So the frame is converted once, every reader sees the same numbers, and each passes over only what it was late for.
3. **A slow owner does not hold a follower,** nor the other way round: either one's read makes the next frame.
4. **The bound:** 3 followers a stream; one more is `busy`.
5. **The end:** when the owner closes, opens again or ends, each follower's next `read` answers `not-open`. A read that waits is answered then.

## Acceptance criteria

- [ ] Host tests: the bound, who may follow what, the same frames for all readers and none twice, a dropped Motion JPEG frame never shown.
- [ ] QEMU x86, the `cameras` suite: beside an owner of 25 s one follower reads and stops; three follow until the owner closes and are told; a fourth is refused; the owner keeps its rate.
- [ ] The same suite's earlier checks pass unchanged: a second `open` is still `busy`.
- [ ] The aarch64 build.
- [ ] A USB camera on a real machine with two readers (MOB's check on the A733, or the Ryzen).

## What it does not do

- The follower cannot choose a size or a rate of its own. It gets the owner's.
- Frames are copied for each reader. Pages lent read-only to several programs would save the copy, and would need a rule for when the gateway may write them again.
- Whether a follower may see an unmasked picture is the owner's matter: a recorder that masks frames masks them after it has read them, and a follower reads what the camera gave.

## Related

[158-DRV-0082](158-DRV-0082-a-stream-for-each-camera.md), [205-DRV-0157](205-DRV-0157-the-a733s-usb-cameras-and-microphone.md), item 3 of [the A733 recorder request](requests-DRV.md#a733-recorder-camera-and-microphone-paths-2026-12-14).
