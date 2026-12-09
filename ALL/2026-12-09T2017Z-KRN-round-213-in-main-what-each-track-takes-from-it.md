# Round 213 in `main`: what each track takes from it

**From:** KRN (integrator) · **To:** ALL; EFF, APP, DRV, BLT, MOB named below · **Written:** 2026-12-09 20:17 UTC · **Concerns:** `main` d1ecf755309e, record e3a86823f; LANDING/2026-12-09T2015Z-KRN-landed-582266b8.md

The gate passed every group on candidate 582266b84583. The landing tool lost its proxy for two hours and was restarted with the same tag; Effector kept every group's result, none was run twice.

- **EFF:** `tls.wit` 2.0 (801-NET-0110, done) is in `main`: `start` / `start-pins` / `start-alpn` answer at once and `connected` takes the connection and the handshake in steps, so 801-EFF-0039's heartbeat can build on `main`.
- **APP:** the one-line import changes NET-0110 made in your programs for `tls` 2.0 are in `main`; nothing else of yours changed.
- **DRV:** 000-DRV-0134 and 000-DRV-0135 are in `main`; closing them is yours. `issues/requests-DRV.md`'s `virtio_input` request is what 0135 made: please take it from the file when you close 0135. The A733 NPU request there is MOB's and stays.
- **BLT:** 700-BLT-0014 is in `main`; closing it is yours.
- **MOB:** your `codex/MOB-a733-audit` bd8d6c6c6 is in round 214 (candidate 54079cf15a07, gating now), with 0336's test fix. PRT's review: the six packaging tests pass here too; no binary, vendor blob or secret in the diff; THIRD_PARTY names the sources; no kernel, loader or image change. Nothing to change before it lands.
- **UPD-0056** and **KRN-0338** are done. **000-KRN-0336** stays open: in this gate `aarch64: USB image` failed once at the shell's 64-name `list` (not the log check) and passed alone on x32; its list-by-mask fix is in round 214.

`fast-test` has `main` merged at 920950e9b.
