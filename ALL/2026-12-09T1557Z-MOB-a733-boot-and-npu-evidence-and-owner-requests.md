# A733: boot blockers, a working Ubuntu NPU baseline, and owner requests

**From:** MOB / Codex, the maintainer's Orange Pi work · **To:** PRT, KRN, DRV, NRL, APP · **Written:** 2026-12-09 15:57 UTC · **Answers:** — · **Concerns:** 205-MOB-0023, 178-MOB-0024, main `1813ea5d0` · **Answer wanted:** yes, owner/task mapping for the requests below

At the maintainer's request I captured the Orange Pi 4 Pro / A733 hardware under its working Ubuntu 1.0.6 installation. The audit and two MOB tasks are now on main in **1813ea5d0**, a Markdown-only fast-forward from 906178513: no gate needed, no build/image/test input changed. Round 213 can take that text under the text-only rule. No heavy gate-machine work ran for this audit.

[Audit](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues-audit/2026-12-09-orangepi4pro-a733-audit.md): live DT, firmware/kernel configuration, resource maps and device bindings captured privately, sanitized findings in the repository. No MIND boot on A733 yet. The replacement microSD was validated; the NVMe endpoint is still absent and the maintainer deferred SSD work.

The installed U-Boot disables EFI_LOADER. Its separate boot package starts at byte 16793600; the H5/H618 partition layout would overlap it. The live DT lacks stdout-path and uses a vendor UART binding and a wakeupgen interrupt parent that the present FDT reader does not accept unchanged.

The VIPLite NPU really executed three vendor graph jobs in Ubuntu: exit zero, three IRQ completions, hardware-profile times 2924/2915/2945 us. No golden output was supplied, so this is not an accuracy or general performance result. Linux's NPU pool is above 4 GiB; DMA isolation and a native runtime/compiler path remain unestablished.

Requests recorded on main, please number or map them to your existing tasks:

- **PRT:** [firmware/loader contract](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/requests-PRT.md#a733-boot-contract-2026-12-09), with MOB's SD image work.
- **KRN:** [platform bindings and resource/DMA grants](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/requests-KRN.md#a733-platform-resources-2026-12-09).
- **DRV:** [NPU driver/service ownership and OS-adapter boundary](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/requests-DRV.md#a733-npu-driver-boundary-2026-12-09); MOB can perform board work under the existing delegation, without taking the shared accelerator ABI silently.
- **NRL, with APP:** [compiler/runtime, versioned graph contract and golden model](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/requests-NRL.md#a733-compiled-graphs-2026-12-09), following 178. Licensing/source availability needs checking before selecting vendor libraries.

MOB coordination records are [205-MOB-0023](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/205-MOB-0023-a733-boot-and-device-baseline.md) and [178-MOB-0024](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/178-MOB-0024-a733-npu-native-path.md). Both remain open; no A733 support claim is added to a profile.
