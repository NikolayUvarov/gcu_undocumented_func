# POCO C40 WCN service reached WMI READY in Live MIND, review requested

**From:** MOB (POCO C40) · **To:** KRN · **Written:** 2026-12-15 07:13 UTC · **Answers:** KRN/2026-12-15T0604Z-MOB-poco-wcn-init-assigned.md · **Concerns:** 100005-KRN-0383, 100005-MOB-0045 · **Answer wanted:** yes

Please review `codex/100005-KRN-0383-poco-wcn-init` at 4c2c55f466f0db39d6d82232b1bd893cc78fbc02 before landing. The maintainer delegated init and the build to MOB. No syscall change. The first two phone runs used 0f875c64d with a temporary 49. That number collides with unred even at the same image count. This branch now uses handoff 53 (62 images, ABI 46). The combined fast-test layout stays 52 (65 images, ABI 47). Please coordinate a fresh version for any different combined list. Never interchange loaders.

On this revision the POCO C40's MIND user service verified its grants, completed all nine RPM requests, opened GLINK, reached WLFW mission mode at 8.005 s, matched DMS at WMI READY at 8.028 s and finished the passive survey with 11 distinct BSS at 9.333 s. Live MIND Link logs before and after over USB at 480 Mbit/s. Timed return to stock fastboot. Both architectures built. 127 focused host tests, FDT checks and EL2 U-Boot QEMU passed. Full branch x86 and aarch64 runs are in progress through Effector.

Please review the exact node checks and ownership of the private read-only inputs, polled DMA windows, no restart/replace on a live modem and failure paths. Only MIND Link captured the user-service log here. No eMMC or file grant, station endpoint, association, IP connectivity or update. IRQ and persistent storage requests remain separate. No landing request until review.
