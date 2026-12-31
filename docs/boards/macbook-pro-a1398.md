# MacBook Pro (Retina, 15-inch, Mid 2012, A1398 — `mind-core-i7-3615qm`)

**Configuration (`MC-12.1`):** Apple MacBook Pro A1398 (`mind_353abc18de2dbd0e` in Effector, default shell hostname `mindcore`), Intel Core i7-3615QM (`8` logical CPUs, `FPU=XSAVE+AVX`, `SMEP`, `TSC 2294 MHz`, LAPIC timer `6235` per tick), `8,146,223,104` B (`7,768 MiB`) physical RAM, `2880x1800` BGR UEFI GOP framebuffer (`stride 4096`, `0x90020000`), Broadcom `BCM4331` PCIe 802.11n Wi-Fi (`04:00.0`, `bcm_wifi` `card2`, MAC `B8:F6:B1:1B:0F:07`), SMP `bq20z451` Li-ion battery (`8460 mAh`, `10950 mV`), internal SATA SSD on AHCI port 0 (`490,234,752` sectors, untouched), booted from an MBR USB flash disk (`usb_storage`, `PARTUUID be1afdfa-01..03`: partition 1 EFI/boot FAT16, partition 2 `LOG:` FAT16 `65,390 KB`, partition 3 `blockstore` `262,144` sectors), connected over a `CH340` USB-serial / RS-485 link at `460,800` bit/s (`usb_serial` + `link` serving `data/link/`) to `LEG9` (`COM17`, Windows `effector485.exe` listening on `127.0.0.1:8485`).

All facts below hold specifically for booted release **`202612130732`** (source branch `codex/205-MOB-0023-ryzen-mac-1213`, commit **`e1dca78729d1cf18705b77d36b2147ac1ed9b970`**, manifest `179a6d775c28c924`, Slot A, ABI 46) (`MC-12.1`, `MC-12.2`, `MC-12.3`).

## 1. Verified runtime baseline (`2026-12-29` Effector & `2026-12-30` `COM17` MIND Link)

- **Long-uptime stability (`2026-12-29T05:10:04Z`..`2026-12-30T08:54:38Z`):**
  - Native HTTPS Effector `health_check` (`20261229050955.409728301_003243`): `"healthy: up 1371223 s, 39 services running"` (continuous uptime of `16.9` days up to `1,464,332 s` before `LNK`'s reboot tests `000-LNK-0065`/`0066` on `2026-12-30`), `collect_logs` `ring` (`20261229051008.093120117_003244`, `358,022` B, `2,048` lines, SHA-256 `3b4a08b16214414730311199a3fda9c5741645d205a067283afbaed77ec1bb45`).
  - Volumes: `ram:` (`ramdisk` FAT16) `8,306,176` B (`7.92 MiB` free); boot volume (`/`, `data/link/`) `433,045,504` B (`413.0 MiB` free).
- **Live `effector485` `COM17` cable diagnostic & harness run (`2026-12-30T09:42:01Z`, reservation `R-RH5XVWSK`):**
  - Command run from WSL2 on `LEG9` (`192.168.2.222/24`, mirrored networking) against Windows `effector485.exe` (`ea07414d0`, `http://127.0.0.1:8485`):
    ```bash
    python3 scripts/hardware/verify_dev_com_cable.py \
      --effector485 http://127.0.0.1:8485 \
      --mgit-branch claude/audit-2026-10-09 \
      --msgd-bind 192.168.2.222:0 \
      --msgd-public-ip 192.168.2.222 \
      --report-out mbp_cable_evidence_20261230.json
    ```
  - Machine-readable `MC-12.1` report (`mind-core-mc-12.1-cable-evidence/1`): SHA-256 **`7b12f9f05686a5b581d36e2646928563007376e091bedb7768d73c7c8df355cc`** (`lease_released: true`, `cleaned_up: true`, Console 1 restored via `ctrl-alt-f1`):
    - `hello` (`MIND Core link, protocol 1, payload up to 1024`): SHA-256 `cb8c314740b8b5baa8e8f05a8ea48be4943a7316f55bc436ae7ad94d8e2d6707`.
    - `boot_log_head` (`65,567` B, `0.287 init: [INIT] BUILD: BRANCH codex/205-MOB-0023-ryzen-mac-1213, COMMIT e1dca78729d1`): SHA-256 `d1ed256530e82523b9dcb0b39ce574621f6cd3c6f33b7d53994eee6026f9f5b3`.
    - `free` (`7768 MiB`, `150 MiB` in use, `7618 MiB` free; `FRAMES_FREE=7988801592`): SHA-256 `36f237d0811872916a07a43d808569120b71ab8079f4f9cf8c3182d5bdf1938d`.
    - `ip` (`CARD 2 MAC B8:F6:B1:1B:0F:07 IP 192.168.2.100/24 GATEWAY 192.168.2.1 DNS 8.8.8.8 WI-FI DEFAULT`): SHA-256 `0b6f7ab2906d8cf29e1a3099c5597f6fcc8fdd55a270d1fc83f4dea49ad4335b` (`0%` packet loss over `35` ICMP echoes to `192.168.2.1`, `2.39/14.44/46.24 ms` min/mean/max).
    - `netpolicy` (`netcheck 192.168.2.1 icmp` and `effector 37.140.216.52 tcp 443 31536000 10000000000`, `78` B, unchanged before and after): SHA-256 `b60dfd60c5fd04e08487276540e1dc46499e7e3a439cbe4ab9f6c8404eedefdf`.

## 2. Negative and boundary findings on `202612130732` (`e1dca78729d1`)

1. **`netpolicy` `NoPolicy` precedes runtime `socket::ask` (`MC-11.6`, [650-DEV-0001](../../issues-done/650-DEV-0001-mini-git.done), [950-COM-0003](../../issues-done/950-COM-0003-msg-console-client.done)):**
   - The active policy on `mind-core-i7-3615qm` contains rules only for `netcheck` and `effector`.
   - In `netpolicy/src/main.rs` (`Broker::prepare`, unchanged between `e1dca78729d1` and `main`), a program with zero matching policy lines is refused immediately with `Error::NoPolicy` (`[NETPOLICY] REFUSED mgit: NO POLICY`), so `shell` lends neither `SLOT_NETWORK` nor `SLOT_TLS` (`NETWORK FOR mgit: NoPolicy`).
   - Because runtime `socket::ask` ([000-NET-0049](../../issues-done/000-NET-0049-a-flow-grant-asked-at-run-time.done), `socket.wit` 2.8) is invoked *through* a program's live `SLOT_NETWORK` grant capability, `mgit` exits with code `6` (`MGIT: github.com: NO NETWORK GRANT`, stdout SHA-256 `c42d64b3966e10e89fa2063aa487325056c1a7abcd674429103365ddef2b79bb`) without generating a Console-2 flow question.
   - `msg.elf` (`mmp/2` E2EE + `<= 256 KiB` E2EE files confirmed staged on disk via `msg --help`, stdout SHA-256 `aee36dd5e954abd88a965f22c03d4c44dfbf3f0681bd078ce0d1327eb37d1ad8`) likewise requires an explicit `msg <HOST> tcp <PORT>` flow line by `MC-11.6` design.
   - **What is needed from the machine's owner to run the network checks without altering policy unasked:**
     - For `650-DEV-0001` (`mgit`): add `mgit dns` (minimal DNS-only grant so `mgit` receives `SLOT_NETWORK` + `SLOT_TLS` and asks via `socket::ask` for `github.com:443` / `codeload.github.com:443` answered with single-run `o`), or explicit `mgit github.com tcp 443 3600 33554432` and `mgit codeload.github.com tcp 443 3600 33554432`.
     - For `950-COM-0003` (`msg` against ephemeral `tools/msgd` on `LEG9` `192.168.2.222`): add `msg 192.168.2.222 tcp 8443 3600 16777216`.
2. **`link` `Store::open` stale VFS handle slot reuse after `get` + `delete`/`rmdir` (`REFUSED CHANNEL 2 KIND 14: CODE 2`):**
   - Observed in `dmesg` (`1561.421 link: [LINK] SENDING _hw/s002.out (113 BYTES)` followed by `1561.427 link: [LINK] REFUSED CHANNEL 2 KIND 14: CODE 2`).
   - Root cause (`link/src/main.rs` `Store::open` + `vfs_server/src/main.rs` `Request::Remove`): `link` keeps the last `GET` `File` open in `self.get = Some(file)` after `GET_CLOSE`. When that file is subsequently deleted via `DELETE` or `RMDIR`, `vfs_server` clears its slot `H` in `self.handles` (`self.handles[H] = None`) while `link` still holds `File { handle: H }`. On the next `GET_OPEN`, `File::open` runs *before* `self.get` is dropped, so `vfs_server` allocates the same lowest free slot `H` to the new file, and `self.get = Some(file)` immediately drops the old `File { handle: H }`, sending `vfs::close(H)` and closing the newly opened handle before `GET_DATA` (`KIND 14`) reads from it.
   - Workaround in `scripts/hardware/verify_dev_com_cable.py` ([650-DEV-0023](../../issues-done/650-DEV-0023-cable-harness-nopolicy-wsl-and-handle-fixes.done)): keep `.out` files until `cleanup_workspace()` and, if a prior run left `link` on a stale slot, hold one VFS slot from `shell` on Console 2 (`sleep(2500)`) during a 3-byte prime `get` so `link` advances onto a fresh handle with zero leaked handles. Fix requested of `LNK` in [issues/requests-LNK.md](../../issues/requests-LNK.md) (`self.get = None;` before `File::open`).

## 3. Verified live `mgit` (`650-DEV-0001`) and `msg <-> tools/msgd` (`950-COM-0003`) runs over `COM17` (`2026-12-30`)

- **Owner-approved permanent `netpolicy` lines (`2026-12-30`):**
  - Added on `mind-core-i7-3615qm` via `netpolicy add` (`netpolicy` SHA-256 **`1441b3c8004d315fb49ca9ac6d9ba2d88a8c55461fd9df328bbbc30699501cf4`**):
    ```text
    netcheck 192.168.2.1 icmp
    effector 37.140.216.52 tcp 443 31536000 10000000000
    mgit dns
    mgit github.com tcp 443 86400 268435456
    mgit codeload.github.com tcp 443 86400 268435456
    msg 192.168.2.222 tcp 8724 86400 67108864
    browse mgit public tcp 443 86400 268435456
    ```
  - Why `browse mgit public tcp 443 86400 268435456` is needed alongside `mgit github.com`: GitHub's DNS answers rotate across `140.82.121.3` and `140.82.121.4` (`netpolicy` resolved `.3` while 240 ms later `mgit` resolved `.4`); `browse mgit public tcp 443` admits public-IPv4 HTTPS (`mind::network::public`) while refusing private/LAN ranges and auditing every connected host in `netstack`. Port `8724` on `LEG9` (`192.168.2.222:8724`) passes Windows Firewall directly into mirrored WSL2.
- **Unified live `COM17` verification (`2026-12-30T12:56:33Z`, reservation `R-KA56LCB2`):**
  - Command run on `LEG9` against `http://127.0.0.1:8485` (`COM17` CH340 at `460,800` bit/s):
    ```bash
    python3 scripts/hardware/verify_dev_com_cable.py \
      --effector485 http://127.0.0.1:8485 \
      --mgit-branch claude/audit-2026-10-09 \
      --msgd-bind 0.0.0.0:8724 \
      --msgd-public-ip 192.168.2.222 \
      --report-out mbp_cable_verified_20261230.json
    ```
  - Machine-readable `MC-12.1` report (`mind-core-mc-12.1-cable-evidence/1`): SHA-256 **`5772e3baf81328982c3c8eeb918e9510f394ccb5617e33c869416ccbbb37ea6c`** (`lease_released: true`, Console 1 restored; preceded by `--skip-mgit` `msg`-only confirmation at `2026-12-30T12:48:06Z`, reservation `R-55VEKDR5`, report SHA-256 `072f12f66af0dc5ee798562b9b7a843360ffea4f461e213de85dfc31570c5072`):
    - **`mgit` ([650-DEV-0001](../../issues-done/650-DEV-0001-mini-git.done)) — `verified`:** `mgit clone --depth 1 -b claude/audit-2026-10-09 https://github.com/NikolayUvarov/gcu_undocumented_func.git data/link/mgit_hw` checked out commit **`d687d5b9db783207b76d97cca8d323be83ec3728`** (`clone_stdout_sha256: 5ef0da2bd473e4e63d5a020d3a0c7bbb7f1ff151f43fb4e05d541f7604235b39`), `mgit verify data/link/mgit_hw` verified all **`1,126` files** against their Git blob SHA-1 IDs (`verify_stdout_sha256: c4a810bc2d502b0b8303132236d00fea264a87fdc1774a34c23a23eb3b9045c9`), and `rmdir mgit_hw` deleted `data/link/mgit_hw` (`cleaned_up: true`). On `202612130732` (`e1dca78729d1`), `mgit.elf` enforces `Limits::default().max_total_bytes = 48 MiB` (`memory: 96` MiB), so `claude/audit-2026-10-09` (`7.78 MiB`, `1,126` files) fits while December `main` (`> 140 MiB` unpacked) exceeds that bound (`MC-12.1`, `MC-12.3`). Single-packet UDP DNS over `bcm_wifi` 802.11b can transiently time out once (`NOT RESOLVED (Timeout)`), and recursive `rmdir` of `1,126` files on USB FAT16 takes ~15–20 s while `effector485` waits ~5 s per frame; `verify_dev_com_cable.py` retries both cleanly.
    - **`msg` <-> `tools/msgd` ([950-COM-0003](../../issues-done/950-COM-0003-msg-console-client.done)) — `verified`:** `tools/msgd` on `LEG9` (`https://192.168.2.222:8724`, TLS 1.3 SAN `IP:192.168.2.222`, Ed25519 SPKI SHA-256 `6e051c32fb4a6858d31bd93f43df11cab30dc7974aac329b2e4a0b2dc8e547d6`) and `msg.elf` on `mind-core-i7-3615qm` (`192.168.2.100`) registered two accounts, exchanged an `mmp/2` E2EE direct text message and a `12,344`-byte E2EE file attachment (saved file SHA-256 **`6fe68cb20e2cb4fbc95eccc6a8c4ab4894c384aa18eb351451387ee0339dc432`**), verified `[delivered]` (via `msg wait --peer`) and `[read]` (via `msg read`) marks on the sender, and scanned `tools/msgd`'s entire store and `audit.log` (`5` files, `17,930` B, **`0` plaintext or filename bytes**).
