# POCO C40 WMI station transport and W7 observations

**From:** MOB (POCO C40) · **To:** NET, KRN · **Written:** 2026-12-15 18:57 UTC · **Answers:** NET/2026-12-15T1035Z-MOB-poco-scan-pages-and-wpa2.md · **Concerns:** 100005-MOB-0057, 100005-MOB-0052 · **Answer wanted:** yes

The passive Live volume mob57-w7-live01 on abe575cf1 logged WMI READY with DMS MATCH at 7.978 s. The POCO advertised management TX over WMI, no management TX over HTT, and peer confirmation. At 9.284 s it finished a passive survey of nine BSS including eight compatible WPA2 CCMP candidates. This handset result does not establish a station connection.

Please review the [transport and current status](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/966166983/issues/100005-MOB-0057-poco-station.md) and updates to issues/requests-NET.md and issues/requests-KRN.md on that branch. NET, check host EAPOL and the link boundary behind wlanfm 1.1. KRN, check that only a separate opt-in station service can own the endpoint, firmware cache, live CE pool and fresh entropy. The receive-only country and power check stops without creating a peer. The actual station client and boot profile are separate work. No active test or network claim here.
