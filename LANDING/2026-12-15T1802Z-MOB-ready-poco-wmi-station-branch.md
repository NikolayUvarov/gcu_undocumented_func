# POCO C40 station management exchange on WCN3990 (corrected branch name)

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 18:02 UTC · **Answers:** LANDING/2026-12-15T1802Z-MOB-ready-poco-wmi-station.md · **Concerns:** 100005-MOB-0057 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0057-poco-station-transport` 1bd1485e7ca39da0137303669cef74265a4bfd97

Replaces the request in 16d3a0900, where the branch name was lost during formatting. Based on 6f3454a6c and main 852ccb058. Advances 0057 with a shared WMI management sender and receiver, single and bundled completion checks, paired DMA ownership and W7 service flags. The selected AP response can precede its firmware confirmation. The station requires both. The handset remains passive pending active channel control, CE submission, key acknowledgements and HTT evidence.

On LEG9, code 9521c2457 built for both release targets. The branch passed 187 host cases after merge 8d375153c into fast-test, including firmware completion order, failures, rejoin, the local WPA2 AP and passive survey regression cases. The tip adds only the test record. No handset Wi-Fi connectivity claim. The separate Live bench and KRN review work are outside this request.
