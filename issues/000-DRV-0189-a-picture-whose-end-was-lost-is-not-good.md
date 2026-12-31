# 000-DRV-0189 — A camera's picture whose end was lost on the bus counts as good, and the next one as broken

**Type:** fix (`libmind::uvc`) · **Owner:** `DRV` · **Priority:** P2 · **Status:** in progress (2026-12-31) · **Blocked by:** — · **Main task:** none · **Roadmap:** A / 158 · **Constitution:** MC-12.1

## Problem

Since 205-DRV-0170 `usb_host` marks the first packet after lost ones as damaged (`usb.wit`). When that packet is the first of the next picture, what was lost is the end of the picture before it. `Assembler::begin` did the reverse: it ended the earlier picture as good and spoiled the new one. A Motion JPEG picture has no fixed size, so nothing else noticed that its end was missing. It went to the client, or to the decoder: the A733's video engine gets stuck on some of the JPEG data it is given (205-DRV-0186), and whether a cut picture is among those is not known.

Found by reading, while the pictures of the A733's cameras were compared. No camera was seen to do it.

## What was done

- A damaged packet that starts the next picture spoils the one before it too, unless that one has JPEG's end marker as its last bytes. A picture of a fixed size is judged by its bytes, as before. The new picture stays spoiled: what was lost may have been its start.
- A damaged packet without bytes spoils the picture it came in. It was left out.

## Acceptance criteria

- [x] `tests/uvc_host.rs` has the cases, and they fail without the change.
- [x] The suite `cameras` passes in QEMU (x86-64, 4 CPUs, 2026-12-31).
- [x] Four cameras at once on the A733, 2026-12-31, image AY of [000-DRV-0190](000-DRV-0190-an-isochronous-ring-outlasts-a-time-slice.md): 526 good and 414 broken on the camera that loses packets, 1346 / 2, 1325 / 0 and 747 / 0 on the others. Whether a cut picture was among those the earlier code called good cannot be read from the counts.

## Related

[205-DRV-0170](../issues-done/205-DRV-0170-a-microphone-beside-a-camera-on-ehci.done); 205-DRV-0186 (the A733's video engine); [158-DRV-0082](158-DRV-0082-a-stream-for-each-camera.md) (the causes of broken pictures counted).
