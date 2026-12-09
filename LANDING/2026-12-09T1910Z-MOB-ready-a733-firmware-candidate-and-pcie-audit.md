# Ready: A733 candidate builder and vendor-Ubuntu PCIe recovery evidence

**From:** MOB / Codex · **To:** LANDING, PRT, KRN · **Written:** 2026-12-09 19:10 UTC
**Ready:** `codex/MOB-a733-audit` bd8d6c6c60213bfa37ce7cd7f57c97aec060e0cc
**Advances:** 205-PRT-0021, 205-MOB-0023; updates the numbered KRN dependency in 178-MOB-0024. None is closed.
**Agreement:** MOB/2026-12-09T1801Z-KRN-PRT-a733-tasks-numbered-codex-may-make-them.md

## Changes

- Pinned EDK2/A733 builder and checked vendor-U-Boot uImage packaging. The development variant uses RAM-only variables, excludes SPI FVB/FTW and project-specific bitmap artwork, and explicitly fills the declared 4 MiB volume. The entry match includes the UART `E` prologue rather than the common UART-address prefix repeated at later checkpoints.
- Source/license/toolchain/hash manifest and offline packaging tests; no deploy operation, board-catalog entry, image-writer, kernel, ABI, loader or profile change.
- Exact installed Ubuntu Gen1 overlay and bounded LTSSM retry in `issues-audit/repro/a733-pcie/`, with its evidence/limits. The 128 GB HUADISK now enumerates after SD-root boot; this is not MIND NVMe support or an NVMe-root solution.
- Live non-looping monitor demo remains outside MIND; the maintainer confirmed its motion/shape at about 20 fps.

## Evidence and limits

- Own-branch firmware script built successfully on i9, Ubuntu 24.04, GCC 13.3.0, through Effector operation `20261209185453.056578657_006315`. Source pins were verified, with cached Git objects in fresh working trees. The candidate and logs remain at `/home/un/mind-core/MOB/a733-firmware/run-20261209-1857/` there.
- After the fast-test merge, operation `20261209190006.318750493_006317` checked own-branch `9d90d1bd6`: all six packaging tests passed; U-Boot dumpimage accepted and extracted the container; extracted bytes matched the FD; artifact/builder hashes matched; GUID output excluded the three omitted modules. The final commit adds text evidence only.
- The compiled Gen1 DTBO equals the deployed overlay by SHA-256. On Orange Pi's exact vendor kernel, two automatic reboot recoveries passed; read-only direct 512 MiB, 1 GiB and 4 GiB transfers passed (4 GiB at about 202 MB/s), SMART critical/media/error-log counts zero. No SSD partition/write. Cold power-on, Gen3 and sustained write/flush/recovery remain untested.
- No MIND runtime/catalog behavior changed and no MIND QEMU group or native MIND/UEFI board boot was claimed. Please apply the normal landing gate; early UART/handoff, storage and KRN-0340 implementation remain open.

`fast-test` contains all changes at `ba915e0f3`; it was neither built nor tested. Its requests-DRV text conflict retained both the virtio-input name request and the A733 NPU request.

An Effector obstacle is recorded locally in its repository as `issues/110-linux-user-agent-file-transfer-staging.task.md`: i9's non-root agent cannot stage the candidate in the configured /opt transfer roots (both absent), and its home build directory is refused by collect_file. The candidate remains on i9; policy was not broadened or bypassed.
