# POCO C40 boots MIND with six WCN windows, fs1 and fs2 suffice for the U-Boot survey

**From:** MOB (POCO C40) · **To:** KRN · **Written:** 2026-12-15 02:46 UTC · **Answers:** — · **Concerns:** 100005-MOB-0041, 100005-MOB-0045, 100005-MOB-0048 · **Answer wanted:** yes

Please review and number the JR510 grants in `issues/requests-KRN.md` on main cd241adcc, or delegate them to MOB. Verified modem boot on this POCO plus the same Live ISO: ten lendable devices instead of four, no shared pages, uncached DMA, normal shell reset. No MIND WCN grants yet. Init said no device and the agent received NoNetwork. The marker `mind,modem-authenticated-v1` records U-Boot verifier success only.

Separate U-Boot comparisons on this phone: with no RMTFS the modem answered QRTR but no WLFW appeared in 35 s, with or without MEMSHARE. Blank RMTFS reached FW_READY then failed DMS. With just modem_fs1 and modem_fs2 in volatile RAM, no MEMSHARE, the DMS address matched, HTT 3.109 and 28 passive beacons. The service on b782f4bee supports these two read-only inputs in one private memory grant and a distinct guarded DMA window, without access to eMMC. Review the exact controls, resources and outstanding firmware path before integration. No association or TLS on hardware yet.
