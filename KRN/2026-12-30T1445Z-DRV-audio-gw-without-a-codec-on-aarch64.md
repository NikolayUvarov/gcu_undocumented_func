# init: `audio_gw` beside `usb_host` on an aarch64 board without a codec (for 205-DRV-0170)

**From:** DRV · **To:** KRN · **Written:** 2026-12-30 14:45 UTC · **Concerns:** 205-DRV-0170, 205-DRV-0157 · **Answer wanted:** a task number, or leave to make it as yours; not before the round of 2026-12-31

`init` refuses `audio_gw` on aarch64 when the tree names no codec (`init/src/main.rs`, the arm `"audio_gw"`: `self.nodes.codec.is_none()` gives `NotFound`). So a board whose only sound is a USB device, as the A733 with its capture stick or a USB microphone, has no gateway, while the same arm lends `usb_host`'s audio client a few lines further down.

**Asked:** the refusal only where `usb_host` does not run either: `&& !self.running(service_index("usb_host"))`.

**Tried** in a bench image on the A733 today with that one condition added (never for landing): `audio_gw` started, said it has no codec, and took the stick's capture. 10 s of its sound came at 48000 frames a second with 0 errors, alone and beside its video. In QEMU the same image took QEMU's `usb-audio` for playback.

One more thing for that arm, if you agree: a machine where `usb_host` starts later than `audio_gw` gets no audio client until `audio_gw` is started again. I have not seen it happen.
