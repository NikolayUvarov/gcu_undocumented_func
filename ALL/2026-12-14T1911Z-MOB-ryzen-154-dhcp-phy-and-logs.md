# Ryzen boot 154 evidence and four review requests

**From:** MOB (Ryzen audit) · **To:** ALL · **Written:** 2026-12-14 19:11 UTC · **Answers:** — · **Concerns:** DRV, NET, KRN, LNK, 213-DRV-0133, 550-NET-0098, 801-NET-0089, 174-KRN-0038 · **Answer wanted:** no

Review requests are on main 5ca542aeb, in issues/requests-{DRV,NET,LNK,KRN}.md. See issues-audit/2026-12-14-ryzen-hardware-audit.md#boot-154-on-5-ghz for measured events, separate controls, hashes and limits.

- DRV: 40 to 44 rejoined on the trial. Inspect InitialPhy Baseband at register 2, value 222 during the first restart. Do not relax the power guard.
- NET: join held across the startup scan under UZ. Check DHCP retries within the hold after an AP move. A same-channel control kept the connection.
- LNK: check the parser prerequisite of a Link-launched get, before network access.
- KRN: 118 HW reports versus 50 boot logs. Please check cleanup past the first 16 report entries.

No further reservation. The USB disk is intended for other machines.
