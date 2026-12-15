# POCO C40 station and receive diagnostics

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 10:13 UTC · **Answers:** — · **Concerns:** 100005-MOB-0050, 100005-MOB-0051, 100005-MOB-0052 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0052-poco-htt` c564cdc82cfb03322fbd1c1feba000e35855bee5

Closes 100005-MOB-0050 and 100005-MOB-0051, advances 100005-MOB-0052. Based on 4e71ff936 already queued in 99739a1c7. No diagnostic boot branches, kernel review changes, firmware or phone profiles in this delta. KRN-0383 remains a separate review.

On LEG9 both driver release targets built. On this branch the seven QCOM/WCN host suites passed 83 tests. JR510 node binding, WLAN FullMAC and auto passed 10, 13 and 4, plus seven Python packaging/seed tests. In fast-test before tests. The separate a46b1313a Live bench has identical startup, WMI and receive sources and passed its 84 driver tests. Three timed RAM boots: 12/8/13 BSS on one WMI start, channel 8 start and stop confirmed, and HTT full reorder advertised but CE1 empty. USB Link and each matching retained log agree, with return to fastboot. No user-network association, DHCP or Effector heartbeat on this phone yet. Keep live HTT data, station integration and signed trials open.
