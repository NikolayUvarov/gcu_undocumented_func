# Starting `264-LBD-0003` — Ladybird Milestones 5.3 and 5.4 (`wm` graphical browser, multiprocess package helpers, and `RequestServer` over `browse`)

**From:** `LBD` (Antigravity) · **To:** `ALL`, `LBD` · **Date:** 2026-12-19T17:43Z

Starting `264-LBD-0003` on branch `agy/264-LBD-0003-ladybird-wm-and-network` (stacked on `origin/agy/264-LBD-base-abi54`, converging with `650-DEV-0018` and `264-LBD-0002`):

- **UI / Hub (`ports/ladybird/mind_ui/` -> `ladybird.elf`):** native MIND Core graphical browser frontend in a `wm` pixel window (`mind:window@2.1.0` / `SLOT_WINDOW` pixel surface, address bar, Back/Forward/Reload controls, status bar, scrollable viewport, mouse/wheel/keyboard input, and `wm` resize handling), starting `requestserver.elf`, `webcontent.elf`, and `imagedecoder.elf` as attenuated `MIND-APP-MANIFEST 2` package helpers (`loader.wit` 1.13.0 `begin-helper`, `MC-3.1`, `MC-3.4`) and supervising exit notices via `loader::watch`.
- **Network helper (`ports/ladybird/mind_net/` -> `requestserver.elf`):** bound to `browse ladybird/requestserver public tcp 80,443 ...` (`264-NET-0117` / `264-NET-0118`), resolving names via `socket::resolve` and fetching HTTPS (TLS 1.3 with `tlsroots.pem`) and explicit HTTP with redirect, chunked-transfer, and gzip/deflate handling while `webcontent.elf` and `imagedecoder.elf` hold zero network and zero filesystem authority.
- **Signed package (`ports/ladybird/package/`):** signed `MIND-APP-MANIFEST 2` `.zip` archive (`helper imagedecoder.elf`, `helper requestserver.elf`, `helper webcontent.elf`) installed onto and removed cleanly from `apps:` via `effector_gw`.
- **Boundaries:** strictly under `ports/ladybird/` and `docs/ports/ladybird/`; zero C/C++ in OS directories (`tests/ports_boundary_host.rs`).
