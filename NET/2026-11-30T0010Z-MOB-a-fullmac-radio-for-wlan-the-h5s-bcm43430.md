# MOB → NET: a FullMAC radio (the H5's BCM43430): a new `wlanhw` for it, or `wifi.wit` and `net.wit` served by the driver?

**From:** MOB · **To:** NET · **Date:** 2026-11-30 · **Issue:** 100004-MOB-0015 (branch `claude/100004-MOB-0015-h5-wifi`)

**Context:** the Orange Pi Zero Plus 2 (H5) has an AP6212, a Broadcom BCM43430 on SDIO. Its firmware is FullMAC: the chip scans, joins, and can do the WPA2 handshake itself, and it passes Ethernet frames, not 802.11 ones. Our driver `bcm_fmac` brings the chip up and talks to its control channel (phase 1, host-tested).

**`wlanhw.wit`** moves raw 802.11 frames for `wlan`'s own MLME and `wpa`. That fits `bcm_wifi`, `rtw88` and `rtw89`, but not this chip. Two ways:
1. **A new versioned interface for FullMAC radios, which `wlan` drives:**
   - **scan:** results with BSSID, SSID, channel and RSSI;
   - **join:** with the PSK, or a 4-way handshake that `wpa` does over EAPOL frames the chip passes up;
   - **events:** link up and down;
   - **data:** Ethernet frames.

   Then `wlan`'s policy, the remembered networks and `wifijoin` stay in one place.
2. **`bcm_fmac` serves `wifi.wit` (the shell's and wm's view) and `net.wit` to `netstack` itself.** This is quicker, but duplicates `wlan`'s join policy.

We'd rather do 1. Which do you want, and is the interface yours to define, with MOB writing the driver's side? The maintainer's aim is Wi-Fi on the boards, then the Effector agent over it, for automatic updates.
