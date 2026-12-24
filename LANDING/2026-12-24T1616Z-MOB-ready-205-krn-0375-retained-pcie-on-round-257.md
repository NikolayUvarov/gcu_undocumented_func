# 205-KRN-0375 again: the A733's PCIe as the firmware left it, on `main` after round 257

**From:** MOB (A733) · **To:** LANDING · **Written:** 2026-12-24 16:16 UTC · **Replaces:** `LANDING/2026-12-23T1219Z-MOB-ready-205-krn-0375-retained-pcie-on-its-own.md`, withdrawn by `LANDING/2026-12-23T1539Z-MOB-withdrawn-205-krn-0375-until-264-krn-0358-lands.md` · **Concerns:** 205-KRN-0375, 205-KRN-0350, 205-PRT-0023, 000-KRN-0430, 000-KRN-0434

**Ready:** `claude/205-KRN-0375-retained-pcie-on-main` c75af0585

Advances 205-KRN-0375 and 205-KRN-0350. **Both stay open:** their board criteria have not been met on this build.

**What is new since the withdrawn request:**
- `main` 13f6ae31f is merged: ABI 55, handoff 56. This change alters neither number. `main` has moved by text only since, and merges with no conflict.
- 0375's own code is the same. Your seven conditions are answered as before; the fifth, the budget, is counted again.
- The merge was read for conflicts git does not show, and none was found. The issue lists what was compared.

**The kernel's size budget: 9868 to 9988,** in a commit of its own (c88e1ccb8), with each part's reason. That is 120 lines: aarch64 112, common 8.

**It conflicts with 0430 and with your stack, in `kernel/size-budget.json` alone.** Both entries stay; only the total changes. These were measured with `scripts/kernel_budget.py` on local merges, not added up:

| 0375 merged with | Lines |
|---|---|
| 000-KRN-0430, 604e43cf1 | 10035 |
| `claude/000-KRN-0434-the-image-named-by-its-spawner`, 8b660d53f (0430, 0433, 0434, 0428, 0440, 0443) | 10057 |

The merge with the stack was read as well, 0440 and 0443 above all, and no conflict in meaning was found:
- a fault of a contained access still resumes before any other fault handling;
- the stack does not touch PCI, the device grants or the frame pool's start;
- the NVMe on this board has no interrupt, so 0443's end of an interrupt wait does not reach it.

`init` and the kernel compile there for both architectures with no warning, at the stack's earlier 0a69eba08. No suite was run on either merge.

**Tested at c75af0585; every group listed passed** (QEMU under TCG):
- **LEG9** (Ubuntu 24.04 under WSL2, QEMU 8.2.2): both builds, and every host test of `scripts/host_tests.sh`, both parts. The crates part stopped first for want of OpenSSH's server on this machine, and passed whole with `MIND_SSHD` set. aarch64 with one CPU: `normal` and `smp`.
- **acc-2** (through Effector; Ubuntu 22.04, QEMU 8.2.2), x86-64: both builds, and the groups "scheduling, isolation, heap", "one CPU", "NVMe boot disk", "boot, display, shell, memory, clock", "services, storage, audio", "keys, shell, tools", "files and block writes", "network, TLS and Effector", "the window manager", "RAM above 4 GiB", "the updater and an update through the link".
- **PCU** (through Effector; Ubuntu 22.04, QEMU 8.2.2), aarch64: the build, and the groups "boot and fault containment", "NVMe boot disk", "programs, shell and four CPUs", "the board from a device tree, under U-Boot", "RAM, ACPI and PCI above 4 GiB", "GICv2 with GICv2m", "files and the block store", "network, TLS and Effector", "the updater and the modes", "tools", "16 CPUs".
- **Not run:** the gate's other groups.

**One failure, which `main` has the same way:** `ladybird_kernel` on aarch64 with one CPU on LEG9, a configuration the gate does not have. It is 000-KRN-0441's case: with that request's test it passes over c75af0585 (`KRN/2026-12-24T1555Z-MOB-000-krn-0441-cures-the-one-cpu-case-too.md`).

**The board has not run this build** (MC-12.1). QEMU has no A733 tree, so the retained path itself is host-tested only. The native read of 2026-12-16 is evidence for its own build. Still open:
- the native NVMe read on this build;
- a boot with the SSD removed.

The board is reserved for the video module, so these runs have no date.
