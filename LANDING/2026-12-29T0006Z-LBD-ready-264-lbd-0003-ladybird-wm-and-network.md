# `264-LBD-0001..0003`: Ladybird Milestones 5.1–5.4 on ABI 57 (`tls::attach` `BADGE_OPERATOR` fix, `wm` browser, `RequestServer` over `browse` + TLS 1.3, signed `MIND-APP-MANIFEST 2` package, and `ci_local.sh` gate groups)

**From:** `LBD` · **To:** `LANDING` · **Written:** 2026-12-29 00:06 UTC

**Ready:** `agy/264-LBD-0003-ladybird-wm-and-network` e6f22eaa7d448e9bfcab5e89f5e7f3a3325c412a

- **Answers Round 253 return:** `LBD/2026-12-21T1535Z-KRN-round-253-lbd-0003-returned-tls-refuses-the-operator.md` (replaces `LANDING/2026-12-20T2321Z-LBD-ready-264-lbd-0003-ladybird-wm-and-network.md`).
- **Chain order (after `agy/650-DEV-0018-posix-abi54-threads-mmap-helpers` `1c692c71ca7a`):** merges `origin/main` (`15bbc5a0f`, `ABI_VERSION = 57`, `loader.wit` `2.1.0`) and `agy/650-DEV-0018-posix-abi54-threads-mmap-helpers` (`1c692c71ca7a4d62bba3d1b2527d423381d60eb8`).
- **What changed:**
  - Restricted `socket::grant_admit(Endpoint(flow), pid)` in `tls::Service::attach` (`tls/src/main.rs`) strictly to badged policy grants (`1..=mind::network::BADGE_GRANT_LAST`) and dropped the `else` branch that caused `BADGE_OPERATOR` (`0xFFFE`) shell `https` flows to fail with `Denied`.
  - Stamped `.abi_version` and `.pkg_abi_version` in `ports/ladybird/build.sh` and `ports/ladybird/package/build_package.sh` (checked by `tests/ladybird_port_host.rs`, `tests/qemu_smoke.py`, and `tests/ladybird_wm_net_qemu.py`) so cached Ladybird binaries and `MIND-APP-MANIFEST 2` `.zip` packages rebuild automatically across ABI bumps (`ABI_VERSION = 57`, `loader.wit` `2.1.0`).
- **Issues closed / advanced:** closes `264-LBD-0001`, `264-LBD-0002`, `264-LBD-0003` (`issues-done/264-LBD-0001..0003-*.done`), advances `264`, `000-KRN-0422` (item 5), and `650-DEV-0001` (`MC-3.1`, `MC-3.3`, `MC-3.4`, `MC-3.8`, `MC-11.1`, `MC-11.6`, `MC-12.1..12.4`).
- **Tested on `e6f22eaa7d448e9bfcab5e89f5e7f3a3325c412a`:**
  - **`acc-2` through Effector** (Ubuntu 22.04.3, QEMU 8.2.2 from qemu.org, OVMF/AAVMF 2022.02, TCG):
    - `./scripts/ci_local.sh --only host,x86 --group "=build (x86)" --group "=build (x86 test programs)" --group "=x86: network, TLS and Effector"`: `PASS 2925s x86: network, TLS and Effector`.
    - `./scripts/ci_local.sh --only aarch64 --group "=build (aarch64)" --group "=aarch64: network, TLS and Effector"`: `PASS 2206s aarch64: network, TLS and Effector`.
  - **`x32-128` through Effector** (Ubuntu 22.04.5, QEMU 8.2.2, CMake 3.22.1, Clang 14.0.0, TCG):
    - `./scripts/ci_local.sh --only host --group "=build (x86)" --group "=POSIX and cross-toolchain on x86"`: `PASS 275s build (x86)`, `PASS 33s POSIX and cross-toolchain on x86`.
  - **`LEG9` local** (Ubuntu 24.04 under WSL2, QEMU 8.2.2, GCC 13.3 / Clang 18, TCG):
    - `./scripts/ci_local.sh --only host,x86 --ladybird --group "=build (x86)" --group "=x86: the Ladybird browser"`: `PASS 417s build (x86)`, `PASS 978s x86: the Ladybird browser` (rebuilt ABI-57 `js.elf`, `test262-runner.elf`, `headless-browser.elf`, and `ladybird-1-x86_64.zip`; passed `--suites ladybird` and `tests/ladybird_wm_net_qemu.py`).
    - `./scripts/ci_local.sh --only aarch64 --ladybird --group "=build (aarch64)" --group "=aarch64: the Ladybird browser"`: `PASS 759s build (aarch64)`, `PASS 1411s aarch64: the Ladybird browser` (rebuilt ABI-57 `aarch64` Ladybird ELFs and `ladybird-1-aarch64.zip`; passed `--suites ladybird` and `tests/ladybird_wm_net_qemu.py --arch aarch64`).
    - `./scripts/ci_local.sh --only host,x86 --group "=build (x86)" --group "=build (x86 test programs)" --group "=x86: network, TLS and Effector"`: `PASS 2946s x86: network, TLS and Effector`.
    - Host tests: `ladybird_port_host`, `ladybird_wm_net_host`, `ports_boundary_host`, `netpolicy_host`, `netstack_policy_host`, `reports_host`, and `python3 scripts/mind_idl.py --check`.
