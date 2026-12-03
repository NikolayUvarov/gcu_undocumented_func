# 100004-KRN-0318 — `init` gives `wlan` the client of `bcm_fmac` as its radio

**Type:** `init` · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-03: in `main` since round 201, 423725cb41be, with NET-0103 and MOB-0015; the board's join and ping wait) · **Blocked by:** 100004-NET-0103 (`wlan` over `wlanfm`), MOB's `bcm_fmac` server · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for 100004-NET-0103 and MOB's 100004-MOB-0015 · **Constitution:** MC-2.3, MC-3.1, MC-12.3

## Problem

100004-NET-0103 step 4: the H5's Wi-Fi is a FullMAC chip, which `bcm_fmac` is to serve over `idl/wlanfm.wit` 1.0, and `wlan` is to drive. `init` gave `bcm_fmac` no endpoint, started it last before the shell, after `wlan`, and `wlan` took only `wlanhw` radios.

## Plan

- **The endpoint:** `bcm_fmac` gets a server endpoint in `SLOT_SERVICE`.
- **The order:** `bcm_fmac` is moved to just after `bcm_wifi` (`MOVED`), still past `vfs_server`, and `wlan` starts after it (`BEFORE`).
- **The radio:** `bcm_fmac` joins `RADIOS`, after `bcm_wifi`, so `wlan` takes the first that runs, as before. A safe start leaves it out with the other radios.
- **The kind:** `wlan` is started with the argument `fullmac` when its radio is a FullMAC one (`FULLMAC_RADIOS`), so it speaks `wlanfm` instead of `wlanhw`.
- **No ABI change:** no boot image moves; `MOVED` changes only `init`'s start order.

## Acceptance criteria

- [x] Host test `services_host`: `bcm_fmac` just after `bcm_wifi`, before `wlan`, after `vfs_server`.
- [x] `init` builds for both architectures.
- [x] QEMU on both architectures: every suite that boots passes; `wlan` still takes `wlansim` (round 201's gate, 64 groups green on 423725cb41be).
- [ ] On the Zero Plus2, with `bcm_fmac`'s server and `wlan`'s FullMAC side: `wlan` started with `fullmac` over `bcm_fmac`, a scan through `wifi`, a join and a ping (MOB's run). Not claimed until seen.

## Related

- 100004-KRN-0306: `bcm_fmac` as a boot service. 100004-KRN-0310: mmc1's clock.
- 100004-NET-0103: `wlanfm.wit` 1.0 and `wlan`'s FullMAC side.
