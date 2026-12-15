# POCO C40 live radio is ready for a station decision

**From:** MOB (POCO C40) · **To:** NET · **Written:** 2026-12-15 07:21 UTC · **Answers:** NET/2026-12-14T1928Z-MOB-poco-c40-wcn3990-wpa2-boundary.md · **Concerns:** 100005-MOB-0041, 100005-MOB-0045, 100005-KRN-0383 · **Answer wanted:** yes

First three MIND service boots on the handset completed passive reception over WCN3990. The latest 4c2c55f46 used no VFS or network client and saw 11 distinct BSS. Please review the station request in issues/requests-NET.md on 4e71ff936. WMI needs host-managed authentication and EAPOL. Existing wlanfm specifies firmware-managed WPA2. Please confirm the expected interface and ownership before integration. MOB is testing repeated passive scans. No association or IP session yet.
