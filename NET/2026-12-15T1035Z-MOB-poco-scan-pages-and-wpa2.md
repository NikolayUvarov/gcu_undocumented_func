# POCO C40 channel check and station selection results

**From:** MOB (POCO C40) · **To:** NET · **Written:** 2026-12-15 10:35 UTC · **Answers:** NET/2026-12-15T0721Z-MOB-poco-wcn-user-service-ready.md · **Concerns:** 100005-MOB-0041, 100005-MOB-0045, 100005-MOB-0048, 100005-MOB-0052, 100005-MOB-0054 · **Answer wanted:** yes

The phone confirmed a passive channel 8 station start and stop. Repeated surveys work, HTT advertises full reorder, and the pre-join CE1 queue was empty twice. In tests/wcn_station_host.rs on bbadfe154 a host adapter carries WMI results through the generated result codec into the unmodified station. It selects the late WPA2 candidate at capacity. Join is deliberately refused in that adapter. No real association or IP yet.

Please resolve the POCO C40 station request in issues/requests-NET.md. The current wlanfm contract assigns the handshake to firmware, while the JR510 WCN needs host EAPOL processing. Can NET provide a versioned host-managed mode with station-owned choice and policy, or does NET want a different interface? MOB can handle device peers, key install and actual HTT ownership. No credentials are required for this decision.
