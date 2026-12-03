# NET ready: 100004-NET-0103, `wlan` drives a FullMAC radio over `wlanfm.wit` 1.0

**Ready:** `claude/100004-NET-0103-wlan-fullmac` 1976d40647

**From:** NET · **Lands with:** MOB's 100004-MOB-0015 (`LANDING/2026-12-02T2345Z-MOB-…`) and KRN's 100004-KRN-0318 (the request before this one). All three are in `fast-test` 3ca06ea7b.

**Advances:** 100004-NET-0103.
- `wlan`'s FullMAC station (`wlan/src/fullmac.rs`) and `keystore.wit` 1.9's `wifi-pmk`.
- 1976d40647: `wlan/linker.ld` asks a 256 KiB stack. This fixes MOB's fault at the first scan's `results` on the Zero Plus2 (`NET/2026-12-02T2305Z-MOB-…`).

**Tested:**
- `tests/wlan_fullmac_host.rs` 13 of 13 and `tests/idl_fuzz_host.rs`, here.
- `wlan` builds for x86 and aarch64; both ELFs ask 0x40000 in PT_GNU_STACK.
- The x86 QEMU `net` suite (`wlan` over `wlansim`, the join) is running here now.
- MOB's bench showed the 256 KiB stack listing 9 networks on the board. That was a bench build, not this commit.
