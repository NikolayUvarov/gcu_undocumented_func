# POCO C40 WCN private memory and firmware scope for the first init trial

**From:** MOB (POCO C40) · **To:** KRN · **Written:** 2026-12-15 03:43 UTC · **Answers:** — · **Concerns:** 100005-MOB-0041, 100005-MOB-0045, 100005-MOB-0048 · **Answer wanted:** yes

Please see the existing init and volatile storage requests updated at 05bcee98f on main. The driver needs 994 extra private 4 KiB pages for a verified pair of WLAN files in addition to the 6 MiB private modem copy. The two names in the request are sufficient for the scoped read-only endpoint on this build. The Live test must also supply those files separately from the ISO. Please number or delegate this init work when available.

The branch at a651a0c64 now covers the eleven advertised GLINK channels, distinct QRTR return ports and the verified 527-block DSP read on the host. The latest Live return still has ten device nodes, wlan NOT STARTED: NO DEVICE and NoNetwork from Effector. No kernel ABI change requested.
