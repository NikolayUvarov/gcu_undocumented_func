# 264-LBD-0003 — Ladybird Milestones 5.3 and 5.4: graphical browser in `wm`, multiprocess package helpers, and `RequestServer` over `browse`

**Type:** task · **Owner:** `LBD` / Antigravity · **Priority:** P1 · **Status:** in progress (2026-12-19) · **Blocked by:** `650-DEV-0018`, `264-LBD-0002` (final convergence) · **Roadmap:** track G / [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) · **Constitution:** MC-3.1, MC-3.3, MC-3.4, MC-3.8, MC-3.11, MC-3.13, MC-5.2, MC-10.3, MC-11.1, MC-11.6, MC-11.8, MC-12.1, MC-12.3

## Problem

Milestones 5.3 and 5.4 of [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) require:

1. **Graphical browser in `wm` (Milestone 5.3):** a small native MIND Core frontend (`ladybird.elf` in `ports/ladybird/mind_ui/`, without Qt) running inside a `wm` pixel window (`mind:window@2.1.0` / `SLOT_WINDOW` pixel surface), drawing an address bar, Back/Forward/Reload controls, a security/status bar, and a scrollable page pixel viewport, handling mouse clicks, scroll wheel, keyboard navigation/URL entry, and dynamic `wm` window resizing, and coordinating the browser's helper tasks over MIND endpoints and shared memory (`MEM_SHARE`).
2. **Least-authority multiprocess helpers (`264-KRN-0358`, `MC-3.1`, `MC-3.4`, `MC-3.11`, `MC-3.13`):** `ladybird.elf` starts `requestserver.elf`, `webcontent.elf`, and `imagedecoder.elf` strictly as named helpers of its signed `MIND-APP-MANIFEST 2` package via `loader::begin-helper`, lending `SLOT_NETWORK` and `SLOT_TLS` (`BADGE_TLS_NO_DEVICE`) **only** to `requestserver.elf`, lending **zero** network and **zero** filesystem capabilities to `webcontent.elf` and `imagedecoder.elf`, and supervising helper exit notices via `loader::watch` without `SLOT_CONTROL`.
3. **`RequestServer` over `browse` (Milestone 5.4, `264-NET-0117`, `264-NET-0118`, `MC-11.6`):** `requestserver.elf` (`ports/ladybird/mind_net/`) operates under `browse ladybird/requestserver public tcp 80,443 ...`, resolves hostnames through `socket::resolve` without raw UDP (`UdpOpen` refused), fetches HTTPS over TLS 1.3 verified against `tlsroots.pem` (and HTTP only when explicitly permitted), decodes chunked transfer and gzip/deflate bodies, follows bounded redirects, and returns status, headers, and payload bytes to `Hub`/`WebContent` over IPC.
4. **Signed package installation and clean removal (`264-UPD-0058`):** `ports/ladybird/package/` builds a signed `MIND-APP-MANIFEST 2` `.zip` package naming `helper imagedecoder.elf`, `helper requestserver.elf`, and `helper webcontent.elf` that streams onto `apps:ladybird/` through `effector_gw` and removes cleanly on uninstall, while keeping **zero** C/C++ files in any OS directory (`tests/ports_boundary_host.rs`).

## Plan

1. **Multiprocess IPC & shared-memory protocol + `ladybird.elf` UI/Hub (`ports/ladybird/mind_ui/`):**
   - Implement the native `wm` pixel-window browser UI/Hub (`ladybird.elf`) over `SLOT_WINDOW` (`mind::windowed` pixel surface), drawing toolbar controls (Back, Forward, Reload, HTTPS/HTTP indicator, editable URL bar with caret, status bar) and blitting `WebContent`'s rendered ARGB32/BGRA32 page viewport with scroll offset.
   - Launch `requestserver.elf`, `webcontent.elf`, and `imagedecoder.elf` via `loader::begin-helper` (`loader.wit` 1.13.0) with strict capability attenuation (`SLOT_NETWORK` + `SLOT_TLS` to `requestserver.elf` only; IPC endpoint + `MEM_SHARE` buffers only to `webcontent.elf` and `imagedecoder.elf`) and `loader::watch` exit supervision.
2. **Network helper (`ports/ladybird/mind_net/` -> `requestserver.elf`):**
   - Implement `requestserver.elf` bound to `ladybird/requestserver` (`264-NET-0117`), resolving names via `socket::resolve`, performing TLS 1.3 HTTPS fetches (`SLOT_TLS` `BADGE_TLS_NO_DEVICE` / `tlsroots.pem`) and explicit HTTP fetches over `SLOT_NETWORK`, handling chunked encoding, gzip/deflate decompression, and bounded redirects, and exposing a diagnostic probe confirming `UdpOpen` refusal under `browse`.
3. **`MIND-APP-MANIFEST 2` packager (`ports/ladybird/package/`):**
   - Package `ladybird.elf`, `webcontent.elf`, `requestserver.elf`, `imagedecoder.elf`, and packaged font/resource assets into a signed `MIND-APP-MANIFEST 2` Effector `.zip` bundle (`scripts/app_package.py --helper imagedecoder.elf --helper requestserver.elf --helper webcontent.elf`).
4. **Engine integration & end-to-end QEMU verification (`x86_64` and `aarch64`):**
   - Merge `650-DEV-0018` and `264-LBD-0002`, link real `LibWeb` + `LibJS` + `LibGfx`/Skia into `webcontent.elf` and `LibGfx` image decoders into `imagedecoder.elf`, routing all subresource fetches (`.css`, `.js`, `.png`) through `ladybird.elf` <-> `requestserver.elf` and image decoding through `imagedecoder.elf`.
   - Run QEMU acceptance tests on both `x86_64` and `aarch64`: stream-install `ladybird` onto `apps:` via `effector_gw`, set `browse ladybird/requestserver ...`, launch `ladybird` inside `wm`, load an HTTPS page (HTML + CSS + PNG + DOM JS + link) from a TLS 1.3 server, verify `wm` screen pixels via QEMU `screendump`, click the link in `wm` and verify navigation + re-paint, verify `webcontent.elf`/`imagedecoder.elf` direct-network denial and `requestserver.elf` `UdpOpen` denial, and verify clean `effector_gw` package deinstall + `tests/ports_boundary_host.rs`.

## Acceptance criteria

- [ ] `ladybird` installs onto `apps:ladybird/` and uninstalls cleanly via `effector_gw` as a signed `MIND-APP-MANIFEST 2` package naming `helper imagedecoder.elf`, `helper requestserver.elf`, and `helper webcontent.elf`.
- [ ] Launching `ladybird.elf` inside `wm` opens a pixel window, spawns `requestserver.elf`, `webcontent.elf`, and `imagedecoder.elf` via `loader::begin-helper`, loads an HTTPS TLS 1.3 page (HTML + CSS + PNG + DOM JS + clickable link) via `requestserver.elf` under `browse ladybird/requestserver`, renders verified pixels read back from QEMU `screendump`, and navigates + re-paints on mouse/keyboard interaction in `wm` on both `x86_64` and `aarch64`.
- [ ] Least-authority checks pass in QEMU (`MC-3.1`, `MC-3.4`, `MC-11.6`): `webcontent.elf` and `imagedecoder.elf` hold zero network and zero filesystem capabilities (direct network attempts fail), and `UdpOpen` inside `requestserver.elf` is refused with `Denied`.
- [ ] `tests/ports_boundary_host.rs` and `scripts/host_tests.sh` pass with zero C/C++ files outside `ports/`.

## Related

[264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md), [264-LBD-0001](../issues-done/264-LBD-0001-ladybird-foundation-and-js-shell.done), [264-KRN-0358](../issues-done/264-KRN-0358-a-packages-own-helper-programs.done), [264-NET-0117](../issues-done/264-NET-0117-resolve-under-a-browse-grant.done), [264-NET-0118](../issues-done/264-NET-0118-socket-and-session-bounds-with-a-reserve.done), [264-UPD-0058](264-UPD-0058-large-application-packages.md).
