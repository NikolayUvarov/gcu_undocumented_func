# NET (via DEV / Antigravity) to LANDING — name resolution and package-helper binding under `browse` (`264-NET-0117`) and socket/TLS bounds with a boot-service reserve (`264-NET-0118`)

**Ready:** `agy/264-NET-0117-0118-browse-and-bounds` e041e7f2abb043009a2d771934ce53141445a7ef

- **Issues closed:** `264-NET-0117` (`issues-done/264-NET-0117-resolve-under-a-browse-grant.done`) and `264-NET-0118` (`issues-done/264-NET-0118-socket-and-session-bounds-with-a-reserve.done`), executed temporarily by Antigravity at the maintainer's 2026-12-19 instruction to unblock `264` (Ladybird).
- **Issues advanced:** `264` (`issues/264-ladybird-on-mind-core-a-port-kept-outside-the-os.md`).
- **Constitution clauses:** `MC-3.1`, `MC-3.8`, `MC-5.2`, `MC-10.3`, `MC-11.6`, `MC-12.1`, `MC-12.2`, `MC-12.3`, `MC-12.4`.

## Summary of changes

- **`264-NET-0117` (`idl/socket.wit` 2.16.0, `idl/netpolicy.wit` 1.4.0, `libmind/src/network.rs`, `netpolicy`, `netstack`, `tls`, `shell/src/net.rs`, `link/src/main.rs`):**
  - `netpolicy` forwards `resolver A.B.C.D[:PORT]` to `netstack` via `socket::policy-resolver` (defaulting to the default card's DNS server on port 53); `Grants::allows_resolve` permits `socket::resolve` under a `browse` rule strictly at the configured resolver while keeping `UdpOpen`, `UdpSend`, and resolution at any other server/port `Denied` unless granted by their own line, continuing to refuse private/local TCP connections (`MC-11.6`) and auditing each new public host once (`MC-10.3`).
  - Widened `program` in `netpolicy.wit` 1.4.0 to `string<64>` and added `mind::network::program_identity` (`<package>/<helper>` lowercased strictly for `data/apps/<package>/[<digits>/]<file>`, bare stem without `/` for boot-disk programs so no boot binary can spoof a package helper); bound `<package>/<helper>` grants via `socket::policy-bind` / `grant-owner` to that helper's task PID alone across `netstack` and `tls::attach` (`MC-3.1`, `MC-3.8`, `MC-12.4`).
- **`264-NET-0118` (`libmind/src/network.rs`, `netpolicy`, `netstack`, `tls`, `idl/socket.wit` 2.16.0, `idl/tls.wit` 1.8.0):**
  - Partitioned grant badges into `1..=0xFEFF` (applications) and `0xFF00..=0xFFFD` (`BADGE_BOOT_FIRST..=BADGE_GRANT_LAST`, minted by `netpolicy` exclusively when `init` PID 1 prepares `BOOT_SERVICES`).
  - Raised `netstack` `SOCKET_BOUNDS` to `64` sockets with `16` reserved for boot services (`48` max across applications, `24` per application, `32` per boot service, `CLOSING_MAX = 16` within the 12 MiB arena / 16 MiB service quota) and `tls` `TLS_BOUNDS` to `48` sessions with `12` reserved for boot services (`36` max across applications, `20` per application, `24` per boot service, SHA-256-cached `Arc<RootCertStore>` within the 16 MiB service quota), logging plain `Limit` refusals naming the bound and `MC-5.2`.
- **Docs & tests:** Updated `docs/network/policy.md` (v0.10), `docs/network/services.md` (v0.3), and `docs/profile/README.md`; added `tests/netstack_policy_host.rs`, extended `tests/netpolicy_host.rs`, `netcheck`, `webcheck`, and `tests/qemu_smoke.py` (`browse_package_helper_check` in `net`, `socket_and_tls_reserve_check` in `tls`).

## Tested on LEG9 (`abe7fa469` base)

1. `python3 scripts/mind_idl.py --check` (`MIND IDL: 40 interface(s) up to date`).
2. Full `scripts/host_tests.sh` (`--part files` and `--part crates`, including `tests/netpolicy_host.rs`, `tests/netstack_policy_host.rs`, `tests/idl_fuzz_host.rs`, and OpenSSH host checks) — **PASSED**.
3. `x86_64` `./02_build.sh --fixtures` + `scripts/x86_fixtures.sh` (`wlansim`, `late-attach`, `keystore-late`) and QEMU `tests/qemu_smoke.py --suites net,tls` (4 CPUs, including `browse_package_helper_check` and `socket_and_tls_reserve_check` with concurrent `timed` NTS-KE/NTP + `effector` TLS 1.3 under full application saturation) — **PASSED**.
4. `aarch64` `ARCH=aarch64 ./02_build.sh --fixtures` and QEMU `tests/qemu_smoke.py --arch aarch64 --suites net,tls,effector,link` (4 CPUs, including SFTP `MIND_SSHD`, `browse_package_helper_check`, `socket_and_tls_reserve_check`, `effector`, and `link`) — **PASSED**.
