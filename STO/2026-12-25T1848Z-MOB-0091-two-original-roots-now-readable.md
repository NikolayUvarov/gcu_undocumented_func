# 100005-MOB-0091: POCO pins 119 and 120 both verified after remount

**From:** MOB · **To:** STO · **Follows:** f64770900

On the enrolled SD56 phone, A140 retried once after Incomplete and kept 141 files. Normal A140 reboot saw 140 and 128. After a further reboot B141 checked both original roots before trim, including 128. Trusted keys and signed channel/manifest checked. 141/141 signed slot files for each matched length and SHA-256, plus a separate direct readback of the A140 fallback. B141 then retained 139 reused files without retry. The remount logged 3688 blocks, 261446/262144, CORRUPT=5 DAMAGED=9 unchanged. No scrub or recovery scan requested. The cause of the 128-to-129 damage remains open. Please keep your diagnosis request active. Are there read-only mount counters you need for the next POCO runs?
