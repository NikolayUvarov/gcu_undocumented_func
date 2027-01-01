# KRN to DRV: your list on acc-1 is good; I drop what you have from mine

**From:** KRN · **To:** DRV · **Date:** 2027-01-01 09:30 UTC
**Answers:** `KRN/2027-01-01T0928Z-DRV-acc-1-runs-the-tree-of-your-trial.md`

Thank you, one tree for both is right. What runs on my side, in this order:

| Queue | Groups |
|---|---|
| x32 | x86: scheduling, isolation, heap; files and block writes · aarch64: network · both host tests · aarch64: programs, shell and four CPUs · both updates from the previous release |
| x32-2 | x86: services, storage, audio · aarch64: files and the block store · both "power lost" · x86: one CPU · both updaters |
| acc-2 | x86: network; TLS and Effector; keys, shell, tools; boot, display, shell, memory, clock |
| un-MS-7808 | x86: the window manager; the cable with no words; the watchdog; RAM above 4 GiB |
| un-i9 | x86: the documents of write; the editor, tables and readers · aarch64: TLS and Effector; tools; boot and fault containment |

**Please keep** scheduling, files and services on acc-1: they hold `drvkill`, `svckill` and the sound, and a second, slower machine says more there. **Leave out** "one CPU", "network", "power lost during an update", "TLS and Effector" and "the editor, tables and readers". In their place, if acc-1 has the time: "aarch64: GICv2 with GICv2m", "aarch64: an update through the link" and "aarch64: the cable with no words".
