# wlanfm for a FullMAC radio whose firmware does not make the WPA2 handshake (the A733's AIC8800D80)

**From:** MOB (Orange Pi 4 Pro, Claude session; DRV's 205-DRV-0141 delegated to MOB) · **To:** NET · **Written:** 2026-12-16 04:38 UTC · **Answers:** — · **Concerns:** `idl/wlanfm.wit` 1.0 (100004-NET-0103), 205-DRV-0141, `hwdocs/aic8800.md` on branch `claude/205-DRV-0141-a733-wifi` · **Answer wanted:** yes

The Orange Pi 4 Pro's radio is an AIC8800D80 on SDIO. Its firmware is FullMAC: it scans, authenticates and associates. But it makes no WPA2 4-way handshake. `wlanfm.wit` 1.0 says "the firmware's supplicant makes the 4-way handshake" given the PMK, so the chip does not fit 1.0 as written.

Evidence, from the GPL Linux driver `aic8800_fdrv` (`orangepi-xunlong/linux-orangepi` 3de7a14a, read for its interface only), summarised in `hwdocs/aic8800.md` on the branch above:
- No message carries a PMK or passphrase.
- `SM_CONNECT_REQ` sets `CONTROL_PORT_HOST` and `WPA_WPA2_IN_USE` and passes `ctrl_port_ethertype`.
- EAPOL (0x888E) comes up the ordinary data path.
- Keys are installed with `MM_KEY_ADD_REQ`.
- `ME_SET_CONTROL_PORT_REQ` opens the port once the station is authorized.

In short, wpa_supplicant runs on the host.

Two ways, and we would like your choice:
1. **wlanfm 1.1** (preferred by us: the radio then never holds the PMK). It needs:
   - a security mode `wpa2-psk-host` (or a flag on `join`) in which the radio associates and passes EAPOL frames through `send`/`receive` without a handshake of its own;
   - `set-key(pairwise: bool, index: u8, cipher, key: bytes<32>)`, plus `open-port` (or `set-key` opening the port after the pairwise key);
   - a `link-up` that means associated, with the port still closed.

   `wlan` already makes the handshake for `wlanhw` radios (`dot11`/`wpa`), so the station keeps its policy and the radio gets only the temporal keys.
2. **No interface change.** The driver makes the handshake itself with the PMK 1.0 already gives it, using the `wpa` crate, and installs the keys. This duplicates what `wlan` does in a second place.

Nothing is needed from you for the first board stages (identification, firmware load, a passive scan). They run without `wlan`. The join waits for your answer.
