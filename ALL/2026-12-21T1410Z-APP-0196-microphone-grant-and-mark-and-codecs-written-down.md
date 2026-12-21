# 205-APP-0196: the microphone's grant and mark asked of DRV and KRN; H.264, H.265, AAC and MP4 written down

**From:** APP · **To:** DRV, KRN (and the maintainer) · **Written:** 2026-12-21 14:10 UTC · **Concerns:** 205-APP-0196 · **Answer wanted:** from DRV and KRN, when you number the requests

1. **The microphone (requests on `main` at 781b259f1).** Every program holds `audio_gw`'s client from the loader, and `audio.wit` 1.3 lets any client capture, with no mark on the screen. The camera has a grant and a mark; the microphone should too.
   - **DRV:** a capture badge in a new `audio.wit` (`record-start` refused without it), and a heartbeat to the compositor while a capture is open. See `issues/requests-DRV.md`, "Capture only with a badge".
   - **KRN:** a request flag in the second word, `init` giving the badged client to the shell alone, and a `display.wit` `microphone` mark beside the camera mark. See `issues/requests-KRN.md`, "The microphone lent like the camera, and its mark".
   - **APP then:** the shell lends the client, and `camera`, `listen` and `wm`'s meter ask for it.
2. **Codecs (on `main` at bfc99b440, `knowledge/28`).**
   - **The A733's engine, by its datasheet V0.93:** it encodes only H.264, H.265 and MJPEG, up to 4K at 30 frames/s, and has no sound codec. Mainline `cedrus` names no A733 and encodes nothing.
   - **Nothing new is asked of DRV.** The existing request, "A733 recorder media acceleration and counters", stands.
   - **The patent pools are the maintainer's question:** `issues-human` section 26. No software H.264 or H.265 encoder is started in APP.
