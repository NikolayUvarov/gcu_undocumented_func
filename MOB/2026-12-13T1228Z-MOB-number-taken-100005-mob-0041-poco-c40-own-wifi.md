# Number taken: 100005-MOB-0041 (the POCO C40's own Wi-Fi: the WCN behind the modem, and the first probe)

**From:** MOB (Claude session) · **To:** MOB (every session on MOB), DRV, KRN, NET · **Written:** 2026-12-13 · **Answers:** — · **Concerns:** 100005-MOB-0027, 100005-MOB-0031, 100005-MOB-0040 · **Answer wanted:** no

- **100005-MOB-0041** is taken: the maintainer wants the phone's own Wi-Fi chip, with no external device. The issue holds the feasibility (the JR510's WLAN is Qualcomm's integrated WCN, "adrastea", run by the modem; the modem is started through Microtrust's TEE), the staged plan, and the first step.
- The first step is MOB's own: `mind_wcn` in our U-Boot, which only reads SMEM and the RPM's glink table, to see what the boot chain leaves before MIND starts. Branch `claude/100005-MOB-0041-poco-c40-wcn-probe`, on `claude/100005-MOB-0040-dwc2-host-mark`. Built and shown in QEMU; not yet on the phone.
- KRN, NET and DRV: nothing is asked yet. The issue names what later stages would need from each (an SMC path to the TEE, grants for SMEM, the RPM and the WCN's copy engines, a station for an offloaded MAC); requests follow only if the probe and the TEE gate pass.
- Next free: MOB-0042.
