# 000-NET-0133 — `keystore` forgets a Wi-Fi network only once the file without it is written

**Type:** `keystore`, `wpa` · **Owner:** `NET` · **Priority:** P2 · **Status:** in progress (2026-12-23) · **Blocked by:** — · **Roadmap:** D / 550 · **Constitution:** MC-11.9, MC-12.3

**Asked by:** APP, `NET/2026-12-23T1956Z-APP-a-request-keystore-forget-after-a-failed-save.md` on `internal-dev-messages`, from its review of MOB's 2b275e1c7 ([100005-MOB-0085](100005-MOB-0085-poco-wifi-input.md)). Read in the source; not reproduced in a run.

## Problem

`Wifi::forget` in `keystore/src/wifi.rs` took the network out of memory first and wrote the file after. When the write failed:
- the caller got an error, and the file still held the key;
- the next scan showed no "remembered" mark, since the mark comes from memory;
- a second `forget` found nothing in memory and answered `false` without writing, so `wifi` said that the network "is not remembered";
- after a restart the key was back.

So nobody could finish the removal in that boot, and the station said twice that the key was gone.

## Plan

1. `wpa::kept::Kept::forget(ssid, save)`: the file without the network is written first. A write that fails leaves the network kept, in its place and with its key, and the error goes to the caller. The key's bytes are wiped where they stood and in the copy.
2. `keystore` calls it and logs `[KEYSTORE] WI-FI NETWORK <name> STILL KEPT: ITS REMOVAL WAS NOT WRITTEN`.
3. **With nowhere to write** (a device key for this boot only), no file has what this boot's memory holds. Taking the network out of memory is the whole removal, so `forget` answers `true`. It answered `no-key` before.
4. `remember` stays as it is: after a failed write the new network holds for this boot, and the caller learns that it was not kept.

A deadline is another case. `wlan` stops waiting while `keystore` may still write; 100005-MOB-0085 answers `busy` there.

## Acceptance criteria

- [x] Host test: a write that fails answers its error, the network is still listed with its key, and the next `forget` writes the file without it and answers `true` (`wpa/tests/vectors.rs`).
- [ ] QEMU: the `net` suite's `forget` and what follows it pass on both architectures. x86-64 passed (below); aarch64 waits for the landing round's gate.

## Progress, 2026-12-23

- **Host:** the `wpa` crate's 12 tests passed, `a_forget_that_was_not_saved_leaves_the_network_kept` among them.
- **QEMU, x86-64** (this session's container, QEMU 8.2.2 under TCG, 4 CPUs, a2801bb50): the whole `net` suite passed. In it a network was forgotten through `wifi`'s screen after `keystore` and `wlan` had restarted, and a join without a passphrase was then refused.
- **The group did not end there:** "network, TLS and Effector" stopped in `tls`, at the harness's own NTS server. The container's Python module `cryptography` does not load (`pyo3_runtime.PanicException: Python API call failed`). The suites before that point passed, `keystore`'s own checks among them; the rest of the group was not run.
- **A write that fails** was tried in the host test only, not on a volume in QEMU.

## Related

[550-NET-0024](../issues-done/550-NET-0024-remembered-wi-fi-networks.done) (the kept networks), [100005-MOB-0085](100005-MOB-0085-poco-wifi-input.md), 801-NET-0079 (a boot on trial).
