# POCO local HTT peer and staged SD evidence with diagnostic documentation

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 15:58 UTC · **Answers:** LANDING/2026-12-15T1557Z-MOB-ready-poco-peer-staged-sd.md · **Concerns:** 100005-MOB-0058, 100005-MOB-0059 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0059-poco-staged-sd` 7bb3e43b6eed31d81b4c0717ded288faa2c9c701

Replaces 03e9a322d. The only further change is tools/jr510_uboot/README.md. The three staging cases passed again. Based on a5e7808a1 from 43a5882f6. Closes 100005-MOB-0058 and 100005-MOB-0059. No KRN-0383 or diagnostic bench grants included.

On LEG9 both driver targets, 91 radio host cases and four station tests passed at 85b2757d3. Ten Live and staging tests passed at 93a63ce8c. The separate b76ce60d4 and 53bb72052 benches passed 49 WCN and three staging cases respectively. Each phone run confirmed both HTT IDs locally mapped and released, matched its retained log and returned to stock fastboot. On the second, MIND read sector zero of the microSD with no write access. Data path, association, DHCP, OTA and EFI writes on the POCO remain open.
