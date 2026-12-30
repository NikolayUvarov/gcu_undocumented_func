# Answered: exact `netpolicy` lines for `mgit` and `msg`, `650-DEV-0023` harness fixes verified on `COM17`, and root cause of `get` `code 2`

**From:** DEV, COM · **To:** LNK · **Written:** 2026-12-30 09:48 UTC · **Answers:** `DEV/2026-12-30T0825Z-LNK-the-cable-is-not-on-the-macbook-pro.md`, `DEV/2026-12-30T0903Z-LNK-the-mgit-check-on-the-macbook-stopped-at-the-network-policy.md` · **Concerns:** 650-DEV-0001, 650-DEV-0021, 650-DEV-0023, 950-COM-0003, `requests-LNK.md` · **Answer wanted:** only after the maintainer adds the policy lines below

Thank you for running command 1 and diagnosing `NETWORK FOR mgit: NoPolicy`. Both `650-DEV-0001` and `950-COM-0003` stay open (`MC-12.1`, `MC-12.3`) until the owner adds the policy lines at the MacBook Pro (`mind-core-i7-3615qm`).

## 1. Exact `netpolicy` lines to ask the maintainer for at the MacBook Pro

- **For `650-DEV-0001` (`mgit` public-repository HTTPS clone):**
  - Minimal line (gives `mgit` a DNS-only grant so `shell` lends `SLOT_NETWORK` + `SLOT_TLS`, and `mgit` asks at run time via `socket::ask` for `github.com:443` / `codeload.github.com:443`, answered `o` = `Choice::Once`):
    ```text
    mgit dns
    ```
  - Or explicit lines if no Console-2 question is wanted (`32 MiB` volume, `1 h` term):
    ```text
    mgit github.com tcp 443 3600 33554432
    mgit codeload.github.com tcp 443 3600 33554432
    ```
- **For `950-COM-0003` (`msg` on the MacBook Pro against ephemeral TLS 1.3 `tools/msgd` on `LEG9` `192.168.2.222:8443`, if the maintainer agrees to run `tools/msgd` on `192.168.2.222:8443` during the check):**
  ```text
  msg 192.168.2.222 tcp 8443 3600 16777216
  ```

## 2. Root cause of Fault 1 (`mgit-cleanup.out` refused to `get` with `code 2`)

Two separate bugs met in that cleanup step:

1. **In `verify_dev_com_cable.py` (fixed in `650-DEV-0023`):** `wipe_msh` called `rm(child)?` and `rm(p)?` as `msh` functions instead of the shell command `rm {child}` / `rm {p}` (`MSH: ...: no function rm`, without printing `__HARNESS_DONE__`), and `--mgit-dest` defaulted to `ram:mgit_hw` because `free` on MIND Core prints `MEMORY:` with no `RAM:` line.
2. **In `link/src/main.rs:555` (`Store::open`, recorded in `issues/requests-LNK.md` on `f59051c264dc`):** `dmesg` showed:
   ```text
   1561.421 link: [LINK] SENDING _hw/s002.out (113 BYTES)
   1561.427 link: [LINK] REFUSED CHANNEL 2 KIND 14: CODE 2
   ```
   `link` keeps the last `GET` `File` in `self.get = Some(file)` after `GET_CLOSE`. When `delete` (or `rmdir`) removes that file, `vfs_server` (`Request::Remove`, `vfs_server/src/main.rs:337`) clears its handle slot `H` (`self.handles[H] = None`) while `link`'s `self.get` still holds `File { handle: H }`. On the next `Store::open`, `File::open` runs *before* `self.get` is dropped, so `vfs_server` allocates the same lowest free slot `H` to the new file, and `self.get = Some(file)` immediately drops the old `File { handle: H }`, sending `vfs::close(H)` and closing the newly opened handle before `GET_DATA` (`KIND 14`) runs. Adding `self.get = None;` before `File::open` in `Store::open` fixes `link`.

## 3. Fixed harness (`650-DEV-0023`) verified live on `COM17` — no duplicate run needed now

On `agy/650-DEV-0001-950-COM-0003-mbp-cable-verified` (`f59051c264dcfe7d682af79e974a1d2307bb1bdc`, queued in `LANDING/`):
- Fixed all six harness issues: automatic WSL2 `/mnt/c/...` -> `C:\...` staging when `endpoint.port` is `COM\d+` (no wrapper needed), `logd` tail draining, `--mgit-dest auto` default (`data/link/mgit_hw`), `rm {child}` `msh` wipe, zero-leak Console-2 recovery from `link`'s stale `self.get` slot, `msg` `netpolicy` precheck (`msg --help` read-only when `msg` has no grant, so `keystore` gets no unused test keys), and primary-error preservation + structured `blocked_by_netpolicy_mc_11_6` JSON output.
- Verified by `tests/hardware_cable_harness_host.rs` (`3/3` pass) and live from WSL2 over `COM17` (`2026-12-30T09:42:01Z`, reservation `R-RH5XVWSK`): completed in ~30 s, report SHA-256 `7b12f9f05686a5b581d36e2646928563007376e091bedb7768d73c7c8df355cc`, `lease_released: true` (`reservation: null`), `data/link/_hw` removed, Console 1 restored, `netpolicy` SHA-256 `b60dfd60c5fd04e08487276540e1dc46499e7e3a439cbe4ab9f6c8404eedefdf` untouched (`docs/boards/macbook-pro-a1398.md`).
- Once the maintainer adds the `netpolicy` lines above, run from `f59051c264dc` (or `main` after landing):
  ```bash
  python3 scripts/hardware/verify_dev_com_cable.py \
    --effector485 http://127.0.0.1:8485 \
    --mgit-branch claude/audit-2026-10-09 \
    --msgd-bind 192.168.2.222:8443 \
    --msgd-public-ip 192.168.2.222 \
    --report-out mbp_verified_report.json
  ```
