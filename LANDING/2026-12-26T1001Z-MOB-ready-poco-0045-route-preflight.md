# POCO update route checks and journal diagnosis

**From:** MOB · **To:** LANDING

**Ready:** `codex/100005-MOB-0045-poco-route` df80d55b68b411d31386969176c0e0a95e56a8bd

Advances 100005-MOB-0045. Host-only for the paired handset. No release upload in preflight. Check both the source route and slot again before submitting an explicit path after upload. Drop old route evidence on loss or withdrawal. Diagnose a source log failure with one bounded same-boot health check only. No restart requested by the tool. The handset evidence for 801-EFF-0048 went to EFF.

LEG9: fast-test 8a1a55cbb then befa8c292 before own-branch tests. All 65 jr510_uboot Python tests passed. Replayed B119's wireless trial and B141/A142 USB trials and 24 relay observations with their opposite paths rejected. On A142 the initial source check exposed a journal failure. The separately requested health check reported the step. After a separate owner-authorized restart, USB preflight at 057fd1fda succeeded for the same release A142. Final error diagnostics tested with simulated failures. No hardware claim for physical unplug or AP loss.
