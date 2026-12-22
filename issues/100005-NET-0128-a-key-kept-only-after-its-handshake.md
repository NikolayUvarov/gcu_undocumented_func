# 100005-NET-0128 — A remembered network's key is kept only after its handshake succeeds

**Type:** `wlan`, `idl` · **Owner:** `NET` (MOB may make it; NET reviews) · **Priority:** P2 · **Status:** NET review accepted, combined Wi-Fi checks passed, awaiting landing (2026-12-22 UTC) · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-11.9, MC-12.4

**Asked by:** MOB, `NET/2026-12-20T1817Z-MOB-poco-remember-after-join-and-country-origin.md` and the section "POCO station follow-up to NET review af91e5ce4" of `requests-NET.md` on `codex/100005-MOB-0069-poco-glink` (d1b2e61f7), after NET's review `af91e5ce41` (point 4) · **Recorded:** 2026-12-20, by the kernel session, which keeps the network track

## Problem

- `wifi join` with `remember` hands the passphrase's PMK to `keystore` (`wifi-remember`) before the join begins (`wlan/src/main.rs`, `secret`). `keystore` replaces any key it kept for the name.
- So a mistyped passphrase replaces a working one. The automatic join then retries the wrong key until a person enters it again. MOB reproduced this in QEMU, and the POCO's touch client already lets a person correct it (100005-MOB-0085).
- wifi.wit 1.4 promises this order: "`remember` has `keystore` keep the network's key …; `unsupported` when it cannot."

## Plan

1. **The next minor version of `idl/wifi.wit`**, whichever is free when this lands (1.5 if it lands before [550-NET-0125](550-NET-0125-a-scan-that-probes-for-named-networks.md)). `join`'s text changes:
   - `remember`: `keystore` keeps the key once this join's handshake has installed both keys with the access point joined;
   - a join that fails, is cancelled by `leave` or another `join`, times out, or loses the radio before that keeps the earlier key, if any;
   - `unsupported` at the call: `keystore` did not answer, or has no room (16 others kept and not this name).

   The version's header says what changed, with the transition (MC-12.4). No 1.4 behaviour is kept.
2. **In `wlan`:**
   - A join with `remember` holds the PMK as a join without it does ([801-NET-0084](../issues-done/801-NET-0084-the-station-joins-again-the-network-a-client-gave-it.done)), and asks `keystore` nothing but `wifi-networks` until the link is up.
   - The confirmation is the first `link-up` of this join for the BSSID joined: over a FullMAC radio, `wlanfm`'s `link-up`; with the station's own supplicant, both the pairwise and the group key installed.
   - Then `wifi-remember`, the PMK wiped, and the held secret becomes `Kept`. Log: `[WLAN] <name> REMEMBERED BY KEYSTORE AFTER ITS HANDSHAKE`.
   - If `keystore` refuses it then, the link stays up, the PMK is wiped when the link ends, and the log says `[WLAN] <name> NOT REMEMBERED: <why>`.
   - Every other end of the join wipes the held PMK. Nothing logs, answers or queries key material.
3. **APP's `wifi` client:** `--remember`'s help says the key is kept once the join succeeds. Recorded as a request in `requests-APP.md` when the version is in `main`.

## Acceptance criteria

- [x] Host tests of the order, as a model of `wlan`'s join:
  - a remembered network joined with a wrong passphrase: `link-down` (`wrong-passphrase`), and `keystore` still keeps the earlier PMK;
  - the same with a right one: kept after `link-up`, and not before;
  - `leave`, another `join`, a timeout and a lost radio during the join: nothing kept, the held PMK wiped.
- [x] QEMU (`wlansim`, x86-64 and aarch64): a remembered network, a join with a wrong passphrase and `--remember`, then a restart of `wlan`: the automatic join uses the earlier key and joins.
- [x] `python3 scripts/mind_idl.py --check` passes. The generated files are committed.

## Progress, 2026-12-20 UTC

- `782810c9f`, `3604a8835` on `codex/100005-NET-0128-remember-after-link` implement `wifi.wit` 1.5. See [the station](../docs/network/station.md). The client help request follows the version landing.
- Host checks on LEG9 passed at `3604a8835`. `cargo test --locked --offline` in `dot11` ran 40 tests. Standalone `rustc --edition=2021 --test` runs of `tests/{wlan_fullmac,wlan_auto,wifijoin,wifi}_host.rs` ran 16, 4, 5 and 20 tests. Cases include the wrong key, a cancelled attempt, a silent or restarted radio, a different or missing BSSID, capacity and refusal after link-up. `python3 scripts/mind_idl.py --check` reported all 40 interfaces current.
- At the same commit, x86-64 QEMU (4 CPUs, `qemu64,+rdrand`, OVMF, `wlansim`) passed the complete `wifi_boot_check` and `wifi_join_check` from `tests/qemu_smoke.py`, 15 PASS lines. A failed replacement with `--remember` left the original key usable on automatic join after restarting both `keystore` and `wlan`. DHCP, gateway echo, country change, radio restart and a join without persistence also passed. The serial log SHA-256 is `8c069c080c82c1dae7e86380122ecd2c7414fb7fe4ff8abd457eac032752ffff`. This run covered the wireless checks, not the rest of the net suite.
- `wlan` built for `aarch64-unknown-none-softfloat`. The handset runs a separate pinned service and has not exercised this change.
- On x32-128 through Effector, revision `65b9a6dda` built with `ARCH=aarch64 ./02_build.sh --fixtures`. The first test harness inherited QEMU virt's network card and stopped at the initial no-card assertion. Explicit `-nic none` removed that extra adapter. The clean second build ran AAVMF with QEMU 8.2.2, virt GICv3, CPU max, four cores, 512 MiB and the built wlansim fixture. All 15 Wi-Fi checks passed. The failed replacement preserved the old key across restart, the automatic join succeeded and the gateway replied. Serial log SHA-256 `83273cb6ad142f48bb4956122dac054407be9a58fae9a8a714ca61e165aafcf4`.
- Both targeted QEMU runs used the fixture setup and complete `wifi_boot_check` and `wifi_join_check` from `tests/qemu_smoke.py`. Neither ran the entire network suite. NET reviewed the radio-loss integration in internal-dev-messages `62d184bc4`.

## Combined station checks, 2026-12-22 UTC

- `aa20fd5ea` contains NET-0131 through `bd1a41afb2`. On driver exit, replacement or silence, withdraw the link or pending attempt first. The station reports Lost. Then clear the offered and held keys. The automatic join must not penalize an access point for the driver's loss.
- LEG9 passed 88 host tests in dot11, wlan_auto, wlan_fullmac, wifijoin and wifi. All 40 interfaces matched the generated files.
- On LEG9, QEMU 8.2.2 x86-64, four CPUs, OVMF, `qemu64,+rdrand`, the requested `wifi_boot_check` and `wifi_join_check` returned all 15 passes. Serial SHA-256 `05e47d186de0685d173fffcf144bf02b208941007073b27c9b9a5e6dfa2a33ef`. The additional two-card `slow_radio_check` returned both passes. During silence the stack took card 2 down, wired replies arrived within 20 ms and the station rejoined automatically. This covers the targeted checks only.

- On PCU through Effector, the same `aa20fd5ea` with AArch64 fixtures and QEMU 8.2.2 passed all 15 Wi-Fi boot and join checks. The automatic join after the failed replacement succeeded. Serial SHA-256 `0a9354e8b13289fe5a45120ef7b6533ff56bf8dcb02f9db410ee0cf52c3801d6`.
- After merging main with NET-0131 already landed, `af62f1634` passed 95 host tests on LEG9 (41 dot11, 18 FullMAC, 4 automatic, 5 wifijoin and 27 wifi). All 40 interfaces matched. QEMU x86-64 with the same settings passed 15 boot and join checks plus two slow-radio checks. Serial SHA-256 of the first pair of suites `d9f32a3a124d2303aa279e648f90923434ae31d1e9f8d685b01df9ee3ab3f6e2`. With the radio silent after a join, the wired card answered within 249 ms. When the radio replied again the automatic join recovered card 2. These wlansim tests do not cover the physical WCN.

## Related

[550-NET-0024](../issues-done/550-NET-0024-remembered-wi-fi-networks.done) (`keystore` keeps the key), [801-NET-0084](../issues-done/801-NET-0084-the-station-joins-again-the-network-a-client-gave-it.done) (a key `keystore` does not keep is held), 100005-MOB-0065 and 100005-MOB-0085 (the POCO's station and touch client), [100005-NET-0129](100005-NET-0129-a-country-set-by-the-build.md).
