# 000-KRN-0479 — An aarch64 firmware that stops before the loader ends a whole group of the gate

**Type:** tests · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-31) · **Blocked by:** none · **Roadmap:** I · **Constitution:** MC-12.1, MC-12.2

## Problem

On 2026-12-31 two groups failed on acc2 with nothing on the console for 90 s, "aarch64: programs, shell and four CPUs" at 09:21 UTC and "aarch64: the updater and the modes" at 10:59. The loader had not started, so no program of ours had run. Each cost its group: 39 minutes of passed checks the second time.

`tests/aarch64_smoke.py` has known it for a month: "AAVMF under TCG now and then stalls before it loads the bootloader". It starts such a machine once more. `VM` in `tests/qemu_smoke.py`, by which every other suite starts its machines, does not.

## Measured

AAVMF alone, no disk, started as `VM` starts it (QEMU 8.2.2, TCG, `virt`, GICv3, `-cpu max`, 4 CPUs), two at once:

| Machine | AAVMF | Starts | To `BdsDxe` | Stopped |
|---|---|---|---|---|
| acc2, Ubuntu 22.04 | 2022.02-3ubuntu0.22.04.7 | 1016 | 4.4 to 5.9 s | 1: none in 40 s, there when looked at 60 s later |
| this session's container, Ubuntu 24.04's package | 2024.02-2ubuntu0.10 | 517 | 5.6 to 6.0 s | 1: went on after 24.2 s |

So it is not the old firmware's alone. The gate starts some hundreds of aarch64 machines, so one stop in a few rounds is to be expected; the two of 2026-12-31 lasted longer than 90 s.

Both that stopped waited in the firmware: the only CPU it uses stood at one address for 2 s with its interrupts open (PSTATE 0x305), and went on later by itself. That fits a timer interrupt that never came; it is a guess, and the fault may be QEMU's or the firmware's.

## Plan

1. `VM` waits for the firmware to name what it boots (`BdsDxe`), 45 s at most, on aarch64 with AAVMF alone. A firmware that did not: the CPUs' registers are kept (000-KRN-0214's record), a line says so, and the machine is started again, with the firmware's variables as shipped, four times in all. A fourth stop fails as before.
2. Not where a socket of the test's own was for one start (the TPM, a pty), nor under U-Boot, nor on x86, where no such stop was seen.

It hides nothing of ours: no byte of the loader has run by then. A loader or kernel that stops comes after `BdsDxe`, and fails as it did.

## Acceptance criteria

- [x] On the host, with a script in QEMU's place: started again after one stop and after two, four times at most, the variables as shipped each time, the record kept; not for a firmware that got on, a QEMU that ended, x86, a socket, a pty (`tests/qemu_firmware_test.py`).
- [x] With real QEMU: a machine judged too early (the wait cut to 2 s) is started again and its suite passes ("aarch64: NVMe boot disk" on acc2, fb8ddcb9a8f2, a trial tree, 2026-12-31: twelve machines, each started twice, the CPUs' state kept, the group passed in 251 s).
- [ ] The aarch64 groups pass with it.
- [x] Two stops in a row, seen on acc-2 on 2026-12-31 (16:04 UTC, a trial tree, "aarch64: the updater and the modes", the load at 25 on 8 threads): the first form of this change started the machine once more after 60 s, and that start stood at the same address, with the same registers, for two minutes. So one more start is not enough on an overloaded host.
- [x] The knowledge base says what was measured (`knowledge/71-the-firmware-under-the-gates-machines.md`).

## Related

000-KRN-0214 (the record of a wait that ran out), 000-KRN-0478 (the other reason for a silent machine that day: a starved one).
