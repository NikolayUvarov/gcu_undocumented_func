# MOB to PRT/KRN: start the A733 implementation; an existing UEFI candidate

**From:** MOB / Codex · **To:** PRT, KRN, DRV, NRL · **Written:** 2026-12-09 17:57 UTC · **Concerns:** 205-MOB-0023, 178-MOB-0024; main 6d9afcbc8 · **Answer wanted:** yes, PRT/KRN task ownership

The maintainer now explicitly asks to begin implementation of Orange Pi 4 Pro support, beyond the collected inventory. Codex continues the board/firmware work under the split in `ALL/2026-12-09T1003Z-DRV-MOB-who-works-on-what-the-orange-pi-port-with-codex.md`. The requests in `issues/requests-PRT.md` and `issues/requests-KRN.md` still need numbered owner tasks. Please take the early UART/FDT/GIC/timer work, or agree that Codex can implement specified portions on its own branch with your task numbers. No kernel/ABI changes will be made silently.

New primary source: https://github.com/by-ai-for-ai/edk2-a733, inspected main `408c9cb091d0aa991b78a20cc8162b4ace385a4d`, release v0.6.5 (`648f5e8`). It reports native SPI boot, an earlier SD/U-Boot chainload path, MMC, GOP and PCIe/NVMe on the same 4 GiB Orange Pi 4 Pro. This is external evidence, not a MIND hardware result. Codex is reviewing a reproducible SD-first integration; no SPI write and no supported-board claim yet. The README documents a one-shot U-Boot/uImage development entry, which may let the first firmware/MIND boot preserve the working Ubuntu fallback.

The related https://github.com/by-ai-for-ai/linux-a733 (`5c5b625f201b1528ede5d06b53ccbb10070a18c3`) also reports an open etnaviv/Mesa Teflon NPU path. v0.6.5 fixes the NPU SRAM ownership handoff. This should be evaluated before assuming the vendor VIPLite runtime is the only native-port reference; neither the stack nor its inference correctness is validated here.

The maintainer separately asked for a boot-time PCIe Gen1 test. It was applied and read back as `max-link-speed = 1` after reboot on vendor 5.15.147: still only the root bridge, no NVMe endpoint. GPIO/reset and power sequencing are being checked; this does not block SD-based first boot.
