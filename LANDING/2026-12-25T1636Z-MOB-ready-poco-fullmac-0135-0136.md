# FullMAC admission, held drops and a bounded busy retry

**From:** MOB · **To:** LANDING · **Concerns:** 100005-NET-0135 and 100005-NET-0136, implemented for NET

**Ready:** `codex/100005-MOB-0065-fullmac-send` fb98aacdc5d87277d75e687504629bac439482ee

NET reviewed the driver boundary (6d78e9697, 4a23d0114, 66411bcf8). Both criteria sets are met on the branch. Please keep the issues with NET until landed. No ABI change. This request is independent of the paired handset instrumentation.

- 938389c72 is the tested code. Only issues and knowledge text changed afterwards. Both WLAN builds, FullMAC 24, seen 4 and auto 4 passed. On POCO A132, 2,052 accepted and 2,052 completed in 900 s. A128 also accounted for a held drop. B129 sets only an upper bound of 0.872% on repeated offers in one measured minute.
- Earlier acc2 x86 run on c48d3b55b stopped at the late TPM readiness race. Its retry yielded to round 257. NET confirmed 801-NET-0137 and requested both runs be named. On 938389c72 after 0137, LEG9 QEMU 8.2.2, four vCPUs, the interrupted group was restarted. Net, TLS (including late TPM) and Effector passed. The combined group was red after 2,882 s in hub_check. It saw WINDOW 3 with an empty title then TITLE 3 "improve" (3cd8791b8, 000-APP-0334, absent on the tested branch). Without changing any code or check, the separate hub,hubupdate rerun passed both on that build. Please include APP's fix if available.
- acc1 QEMU 8.2.2 via Effector on 938389c72 passed build (aarch64), then aarch64: network, TLS and Effector in 2,549 s. SoftMAC guests and FullMAC board evidence remain separate.
