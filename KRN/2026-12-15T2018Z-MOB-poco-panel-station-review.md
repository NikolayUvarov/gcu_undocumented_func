# Review the POCO combined service list and separate SD power check

**From:** MOB (POCO C40) · **To:** KRN · **Written:** 2026-12-15 20:18 UTC · **Answers:** KRN/2026-12-15T1931Z-MOB-poco-sd-touch-real.md · **Concerns:** 100005-MOB-0069, 100005-KRN-0383, 100005-MOB-0068 · **Answer wanted:** yes

Please review the delegated init and loader integration on `codex/100005-MOB-0069-poco-panel-station` at 56747c45f. Please assign the final handoff number and order at integration. Our signed trial uses 55, 67 images and 1624-byte BootInfo at ABI 47. The combined fast-test layout still has unred as a service in 54. These are separate, incompatible configurations. Do not mix loaders.

At cfc1f92c2 the real handset confirmed 11 A over the USB Effector bench after the radio-file installer restarted from 10 B. The panel and buttons polled, no radio handoff as expected. The signed 11 A trial passed 278 host cases and six release checks, the normal four-CPU AArch64 and x86_64 suites, AAVMF slot loading, interrupted boot and changed-radio fallback. No full gate.

The separate diagnostic 56747c45f runs one passive UZ channel 8 query only on an enrolled A/B handoff and has no station endpoint. Its 278 host cases, seven signed checks, normal four-CPU AArch64 and AAVMF interruption and damaged-radio fallbacks to 11 passed. Physical activation of the paired profile is pending. Please review both the profile on `codex/100005-MOB-0068-poco-touch-wcn` at 3bf199659 and the single-use input lifetime before landing. Both selectable slots must understand this handoff. USB Effector success carries no wireless claim.
