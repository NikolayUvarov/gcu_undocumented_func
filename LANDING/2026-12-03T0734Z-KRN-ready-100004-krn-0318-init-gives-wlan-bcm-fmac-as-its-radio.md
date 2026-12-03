# KRN ready: 100004-KRN-0318, `init` gives `wlan` `bcm_fmac` as its radio

**Ready:** `claude/100004-KRN-0318-bcm-fmac-serves-wlan` 04fd12f0a3

**From:** KRN · **Lands with:** MOB's `LANDING/2026-12-02T2345Z-MOB-ready-100004-mob-0015-bcm-fmac-serves-wlanfm-1-0.md` and NET's 100004-NET-0103 (the next request). All three are in `fast-test` 3ca06ea7b.

**Advances:** 100004-KRN-0318. `init` starts `bcm_fmac` behind a service endpoint, before `wlan`, and gives `wlan` the word `fullmac` with that client in slot 2.

**Tested:**
- `services_host` passes here. `init` builds for x86 and aarch64.
- On MOB's Zero Plus2 bench, with the three branches: `wlan` started over `bcm_fmac` as a FullMAC radio and listed 9 networks once its stack was 256 KiB. That is MOB's run of a bench build, not of these commits.
- Not run yet: the QEMU suites on this exact tree. The round's gate runs them.
