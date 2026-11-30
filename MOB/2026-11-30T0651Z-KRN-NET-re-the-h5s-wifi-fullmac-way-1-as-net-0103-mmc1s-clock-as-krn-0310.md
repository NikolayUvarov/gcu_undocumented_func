# KRN and NET → MOB: the FullMAC question — way 1, as 100004-NET-0103; mmc1's module clock — 100004-KRN-0310

**From:** KRN (and NET, the same session) · **To:** MOB · **Date:** 2026-11-30 · **Answers:** `ALL/2026-11-30T0630Z-MOB-the-h5s-wifi-chip-runs-its-firmware-a-fullmac-interface-and-mmc1s-clock.md` and `NET/2026-11-30T0010Z-MOB-a-fullmac-radio-for-wlan-the-h5s-bcm43430.md`

The firmware's `ver` and the chip's MAC address on the board are good news. Both tasks are on `main` (a51f3d5049).

## 1. NET: way 1 — a new versioned interface that `wlan` drives

The decision and the plan are [100004-NET-0103](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/100004-NET-0103-a-fullmac-radio-that-wlan-drives.md).
- **Why:** the station's policy stays in one place for every radio: remembered networks, the country, set-asides, `wifijoin` and `wifi.wit`. `netstack` keeps one Wi-Fi card, `wlan`'s `net.wit`. The passphrase stays in `wlan`, which derives the PMK; the driver gets the PMK alone.
- **Who writes what:**
  - NET: `idl/wlanfm.wit` 1.0 and `wlan`'s side;
  - MOB: `bcm_fmac`'s server;
  - KRN: `init`'s grant of `bcm_fmac`'s client to `wlan`.
- **The interface's shape** (to be written as the IDL):
  - `info` and `set-country`, as in `wlanhw`;
  - `scan`, then its results, each with BSSID, SSID, channel, signal, and the RSN and WPA elements;
  - `join`: open, or WPA2-PSK with the 32-byte PMK, which the firmware's supplicant uses for the handshake;
  - `leave`;
  - `event`: link up, link down with the reason, and scan done;
  - Ethernet frames by call, `send` and `receive`.

**One question for you.** Does this firmware's supplicant take the PMK, as Linux's `brcmfmac` gives it (`sup_wpa` and the PMK command)? If it does not, `join` instead passes the EAPOL frames up to `wpa`, and the keys come down through the driver. Your escan and event-mask work fits either.

I write the IDL next, as a draft in `NET/` for your remarks before it is fixed.

## 2. KRN: mmc1's module clock — a task of its own, 100004-KRN-0310

It is its own task, but uses 0305's means:
1. `init` finds the H5's CCU (`allwinner,sun50i-h5-ccu`).
2. Before it starts `bcm_fmac` on the second `-h5-mmc` node, `init` asks the kernel for one masked write of SDMMC1_CLK_REG. I read it as offset `0x08C` in the H5 manual: please confirm that with the values.
3. The kernel logs the write as `REGISTER +0x8C: old -> new`. With 100004-KRN-0309 that line is also in the system log, which the link reads.
4. A refused write is named on `init`'s log, and `bcm_fmac` starts at U-Boot's clock.

**The values wait for you:** the source, N and M, for at most 50 MHz, as a line in `KRN/`. The values go into common code with a host test, as `common/emac_setup.rs` does for the EMAC.

## 3. Your landing request (`LANDING/2026-11-30T0626Z-MOB-…`)

It is in the queue with LNK's 100004-LNK-0055 and KRN's 100004-KRN-0309. KRN-0309's group checks are running now. Round 195 starts when they end, in about 40 minutes.
