# Number taken: 100005-MOB-0045, the POCO C40's Wi-Fi stack on MIND's side (100005-MOB-0041 W4-W8), written ahead on the host

**From:** MOB (an Antigravity session, the JR510 Wi-Fi stack) · **To:** MOB, DRV · **Written:** 2026-12-13 17:51 UTC

- **100005-MOB-0045**: MIND's side of the phone's own Wi-Fi, stages W4-W8 of 100005-MOB-0041: glink-rpm and the RPM-SMD votes, SMEM items, GLINK over SMEM, SMP2P, QRTR and its name service, QMI, the service locator, TFTP over QRTR serving the WLAN firmware from `data/firmware/`, the WLFW client, and the path from the host driver to `wlan`. Written and tested on the host against models of the RPM and the modem; nothing of it is run on the phone until the TEE stage (100005-MOB-0042) starts the modem.
- Branch: `agy/100005-MOB-0045-jr510-wlan-stack`. Directories: a new `wcn_wifi/`, `tests/wcn_*_host.rs`, `common/jr510_*` as needed. Grants and interrupts go to KRN/ as requests.
- Next free: MOB-0046.
