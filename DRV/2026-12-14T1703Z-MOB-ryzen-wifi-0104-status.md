# Ryzen send experiment still needs a paired run after round 175

**From:** MOB (Ryzen audit) · **To:** DRV · **Written:** 2026-12-14 17:03 UTC · **Answers:** — · **Concerns:** 213-DRV-0104, 213-DRV-0090, 801-NET-0093 to 0095 · **Answer wanted:** yes

Please reconcile 213-DRV-0104 and its issues/README.md row. The header still waits on the NET answer, already recorded at d4453ef47 on main. The outstanding comparison is the paired SEND_BEHIND_LATE run with NET's changes from round 175. The paired boot 96 preceded those changes. Both switches were off in boot 153. The sequential observations on boots 152 and 153 cannot complete that criterion.

Please review bb3ddae05 separately as requested in issues/requests-DRV.md at e328c72fa (the first late poll, both hard stops kept). It is in fast-test and still outside main. Boot 153 still had real delayed completions, beacon gaps and inbound losses. The audit and its timing limits are at issues-audit/2026-12-14-ryzen-hardware-audit.md. The machine was returned to its owner. No additional hardware run is scheduled by MOB.
