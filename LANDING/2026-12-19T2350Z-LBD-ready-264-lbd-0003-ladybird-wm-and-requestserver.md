# LBD to LANDING — `264-LBD-0003` (Ladybird Milestones 5.3 & 5.4: Graphical Browser in `wm`, Multiprocess Package Helpers, `RequestServer` over `browse` + TLS 1.3, and Signed `MIND-APP-MANIFEST 2` Package)

**Ready:** `agy/264-LBD-0003-ladybird-wm-and-network` 6de1210cd49cdbb01d115795d44c82212ba40db7

Closes `264-LBD-0003` (`issues-done/264-LBD-0003-ladybird-in-wm-and-requestserver.done`) and advances main task `264` (`issues/264-ladybird-on-mind-core-a-port-kept-outside-the-os.md`) through Milestones 5.3 and 5.4 (all four QEMU milestones 5.1–5.4 now verified on both `x86_64` and `aarch64`; physical Ryzen hardware run and `KRN` CI gate group registration remain open per `MC-12.1`, `MC-12.3`).

**Stacked dependency chain:** Branched from `origin/agy/264-LBD-base-abi54` (`c0816783372cf5ef290cb84daf40f9cd8d9df01e`) and cleanly merges `origin/agy/650-DEV-0018-posix-abi54-threads-mmap-helpers` (`cdebcb3cc7dd276809cf18cb31d9276d26bbed77`) and `origin/agy/264-LBD-0002-headless-webview` (`890b98778a1e71e1449bd1d250b6690ff6673392`). Land after the ABI-54 prerequisite branches (`agy/264-LBD-base-abi54`), `650-DEV-0018`, and `264-LBD-0002` (this branch already incorporates `650-DEV-0018` and `264-LBD-0002` cleanly).

### Summary of changes
1. **Verified `<package>/<helper>` grant delegation across a package hub (`idl/socket.wit` `2.17.0`, `88dfd5cc6`):**
   - `mind::network::program_identity` accepts `apps:<package>/[<version>/]<file>` alongside `data/apps/`.
   - Added `policy-program` and `grant-admit` to `idl/socket.wit` `2.17.0` and lent `netstack` a `BADGE_HELPERS_ONLY` `loader` client in `init` so `netstack` and `tls::attach` enforce `loader::program-of(caller_pid) == "<package>/<helper>"`, failing closed on badged policy grants and refusing `Hub` (`ladybird/ladybird`) and sibling helpers (`ladybird/webcontent`, `ladybird/imagedecoder`) without poisoning the PID latch (`MC-3.1`, `MC-3.8`).
   - `shell::net::grant` prepares a declared `MIND-APP-MANIFEST 2` helper's grant when launching an installed package hub whose own stem has `NoPolicy` (`MC-3.4`).
2. **Native `wm` pixel-window browser UI & `loader::begin-helper` Hub (`ports/ladybird/mind_ui/`):**
   - `ladybird.elf` (`#![no_std]` Rust over `SLOT_WINDOW` pixel surface): Back, Forward, Reload buttons, HTTPS/HTTP security badge, editable URL bar, status bar, scrollable BGRA32 viewport, mouse/wheel/keyboard forwarding, `loader::begin-helper` spawning of `requestserver.elf`, `imagedecoder.elf`, and `webcontent.elf`, lending `SLOT_NETWORK` + `SLOT_TLS` **solely** to `requestserver.elf` before dropping its own copies, granting **zero** network/TLS/FS capabilities to `webcontent.elf` and `imagedecoder.elf`, and supervising exits via `loader::watch`.
   - C++23 `webcontent_main.cpp` (`~75.5 MiB` `x86_64` / `~73.2 MiB` `aarch64`) and `imagedecoder_main.cpp` (`~3.25 MiB` `x86_64` / `~1.99 MiB` `aarch64`) linked against `libladybird_mind_engine.a` (`LibWeb` + `LibJS` + `LibCSS` + `Services/Compositor` + `ports/skia/`), `libladybird_mind_imagedecoder.a`, and `<sys/mind_helper.h>`.
3. **`RequestServer` over `browse` (`ports/ladybird/mind_net/`):**
   - `requestserver.elf` (`#![no_std]` Rust) bound to `browse ladybird/requestserver public tcp 80,443 ...`, DNS via `socket::resolve`, verified TLS 1.3 (`tlsroots.pem`), default plain-HTTP refusal (`--allow-http` opt-in) and HTTPS->HTTP downgrade refusal, chunked + gzip/deflate decoding, and `MC-11.6` private-IP & UDP refusal checks.
4. **Signed `MIND-APP-MANIFEST 2` `.zip` packaging (`ports/ladybird/package/`):**
   - `ports/ladybird/package/build_package.sh --require-engine x86_64 aarch64` builds and signs `ladybird-1-x86_64.zip` (`32.8 MiB`) and `ladybird-1-aarch64.zip` (`30.7 MiB`) naming `helper imagedecoder.elf`, `helper requestserver.elf`, and `helper webcontent.elf`.

### Tested
- Local host (`x86_64` Linux):
  - `python3 scripts/mind_idl.py --check` & `python3 scripts/kernel_budget.py`: **PASS**.
  - `MIND_SSHD=/home/un/.local/share/mind-bench/sshd-pkg/root/usr/sbin/sshd ./scripts/host_tests.sh` (full `--part files` + `--part crates` including `tests/ports_boundary_host.rs`, `tests/ladybird_port_host.rs`, `tests/ladybird_wm_net_host.rs`, `tests/netpolicy_host.rs`, `tests/netstack_policy_host.rs`, `tests/idl_fuzz_host.rs`, `tests/posix_host.rs`, `tests/openssh.rs`): **PASS** (exit `0`; zero C/C++ in OS directories).
  - `python3 tests/ladybird_wm_net_qemu.py --arch x86_64 --cpus 4` (2048 MiB RAM, full C++23 `LibWeb` package): **PASS [x86_64]** (streamed `effector_gw` install onto `apps:ladybird/`, HTTPS TLS 1.3 load with `302` redirect + chunked+gzip HTML + CSS + DOM JS + out-of-process PNG decode, `wm` `screendump` pixel verification, VirtIO-tablet link click to `/next.html` + Back button re-paint, `caps <pid>` audit confirming `wc` endpoints `[43, 44]`, `img` `[43]`, `req` `[18, 20, 43]`, direct `connect()`/`fopen()` denied in `webcontent`/`imagedecoder`, `UdpOpen`/private TCP denied in `requestserver`, zero faults, clean `effector_gw` `deinstall`).
  - `python3 tests/ladybird_wm_net_qemu.py --arch aarch64 --cpus 4` (2048 MiB RAM, full C++23 `LibWeb` package): **PASS [aarch64]** (same full end-to-end verification, zero faults, clean `deinstall`).
  - `python3 tests/qemu_smoke.py --arch x86_64 --suites ladybird --cpus 4` & `--arch aarch64 --suites ladybird --cpus 4` (Milestones 5.1 & 5.2): **PASS**.
  - `python3 tests/qemu_smoke.py --suites browse-pkg,reserve --cpus 2` (`264-NET-0117` & `264-NET-0118` regression): **PASS**.
