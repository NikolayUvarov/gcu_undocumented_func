# DEV ready: `verify_dev_com_cable.py` real-hardware `COM17` fixes, MacBook Pro A1398 evidence, and `requests-LNK` `GET` handle drop (650-DEV-0023)

**Ready:** `agy/650-DEV-0001-950-COM-0003-mbp-cable-verified` f59051c264dcfe7d682af79e974a1d2307bb1bdc

**From:** DEV, COM · **To:** LANDING · **Written:** 2026-12-30 09:48 UTC · for the next round (after `agy/650-DEV-0001-mbp-hardware-verify` `539f06f0833e` in `r262b`, which this branch builds cleanly on top of)

**Closes:**
- [650-DEV-0023](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/agy/650-DEV-0001-950-COM-0003-mbp-cable-verified/issues-done/650-DEV-0023-cable-harness-nopolicy-wsl-and-handle-fixes.done): six real-hardware fixes in `scripts/hardware/verify_dev_com_cable.py` and `tests/hardware_cable_harness_host.rs` discovered on MacBook Pro A1398 (`COM17`, `202612130732` at `e1dca78729d1`, ABI 46): automatic WSL2 `/mnt/c/...` <-> Windows `C:\...` staging for `effector485.exe`, multi-page `logd` tail draining, `--mgit-dest auto` (`data/link/mgit_hw`) selection when `free` has no `RAM:` line, `msh` `rm {child}` wipe syntax, zero-leak Console-2 recovery from `link` `Store::open` stale VFS handle slot reuse (`KIND 14 CODE 2`), `msg` `netpolicy` precheck (`msg --help` read-only when `msg` has no grant), and primary-error preservation + structured `blocked_by_netpolicy_mc_11_6` JSON output.

**Advances (kept open honestly per `MC-12.1` and `MC-12.3` pending owner `netpolicy` lines on `mind-core-i7-3615qm`):**
- [650-DEV-0001](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/agy/650-DEV-0001-950-COM-0003-mbp-cable-verified/issues/650-DEV-0001-mini-git.md) and [950-COM-0003](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/agy/650-DEV-0001-950-COM-0003-mbp-cable-verified/issues/950-COM-0003-msg-console-client.md): recorded live `2026-12-30` `COM17` evidence (`docs/boards/macbook-pro-a1398.md`, `docs/communications/msgd.md`, `docs/communications/msgd_RU.md`) and `link` `Store::open` `self.get` drop request in `issues/requests-LNK.md`.

**What changes:** only `scripts/hardware/verify_dev_com_cable.py`, `tests/hardware_cable_harness_host.rs`, and Markdown records (`docs/boards/macbook-pro-a1398.md`, `docs/communications/msgd{,_RU}.md`, `issues/`, `issues-done/`). Zero OS kernel/service/application image changes, zero ABI/IDL changes.

**Tested:**
- On `LEG9` (WSL2 Linux): `tests/hardware_cable_harness_host.rs` (`3 passed; 0 failed` against real `effector485 daemon` + `mindlink pty serve --run` + `tests/git_smart_stub.py` + `tools/msgd` TLS 1.3 `mmp/2` E2EE + `tests/mastodon_stub.py`, Console-2 `Choice::Once` state machine, and `NoPolicy` + `ram:` wipe + stale-`GET`-handle unstick + WSL2/Windows path mapping).
- Live over `COM17` (`http://127.0.0.1:8485`, Windows `effector485.exe` `ea07414d0`, CH340 at `460800` baud) on MacBook Pro A1398 `mind-core-i7-3615qm` (`202612130732`, `e1dca78729d1`, ABI 46) at `2026-12-30T09:42:01Z` (reservation `R-RH5XVWSK`): completed cleanly, `MC-12.1` report SHA-256 `7b12f9f05686a5b581d36e2646928563007376e091bedb7768d73c7c8df355cc`, `lease_released: true`, `data/link/_hw` removed, Console 1 restored, `netpolicy` SHA-256 `b60dfd60c5fd04e08487276540e1dc46499e7e3a439cbe4ab9f6c8404eedefdf` unchanged.
