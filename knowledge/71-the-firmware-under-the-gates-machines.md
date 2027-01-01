# The firmware under the gate's virtual machines: a stop before the loader, and a network that wants a random source

**Source:** 000-KRN-0479 and 000-KRN-0439, 2026-12-31: Ubuntu's packages of AAVMF and OVMF under QEMU with TCG, measured by starting them alone. Nothing of EDK2 was read for this.

## AAVMF stops now and then before it loads anything

Started as `tests/qemu_smoke.py` starts it (`virt,gic-version=3,highmem=off`, `-cpu max`, 4 CPUs, 512 MiB, two pflash drives, ramfb, VirtIO keyboard and tablet), with no disk, two machines at once, until `BdsDxe` is on the serial line:

| Host | QEMU | AAVMF | Starts | To `BdsDxe` | Stopped |
|---|---|---|---|---|---|
| acc2, i3-12100, Ubuntu 22.04 | 8.2.2, built there | 2022.02-3ubuntu0.22.04.7 | 1016 | 4.4 to 5.9 s | 1: nothing in 40 s, there when looked at 60 s later |
| a cloud container, 4 CPUs | 8.2.2, Ubuntu 24.04's | 2024.02-2ubuntu0.10 | 517 | 5.6 to 6.0 s | 1: went on after 24.2 s |

- **What it looks like:** only terminal sequences on the console, no `BdsDxe`. The test's own message is then an empty text.
- **Where it stands:** CPU 0 at one address through four readings over 2 s, PSTATE `0x80000305` (EL1h, interrupts open), CPUs 1 to 3 not started. That is a wait for an interrupt.
- **It ends by itself,** after 24 s in one case and between 43 and 103 s in the other. In the gate two of them took longer than 90 s.
- **A guess, not shown:** a timer interrupt that never came, until the timer's compare value was met again.
- **What helps:** the machine started once more. 000-KRN-0479 does it after 60 s, and keeps the CPUs' registers.
- **Not seen with OVMF** on x86-64. It was not measured there.

**AAVMF 2022.02 prints no line of its own at the start.** 2024.02 prints `UEFI firmware (version …)` after 0.1 s. So "no text at all" says nothing of when the older one stopped.

## OVMF 2025.11 has no network boot without a random source

Ubuntu 26.04 (OVMF 2025.11-3ubuntu7.3, QEMU 10.2.1, TCG), QEMU's default network card, no disk:

| Machine | The firmware |
|---|---|
| `-cpu qemu64` | `BdsDxe: No bootable option or device was found` |
| `-cpu qemu64,+rdrand` | `>>Start PXE over IPv4.` |
| `-device virtio-rng-pci` | `>>Start PXE over IPv4.` |

- So a test that expects a network entry among the boot variables gives its machine RDRAND or a VirtIO random device.
- OVMF 2024.02 lists `UEFI PXEv4` with `qemu64` alone, and with RDRAND as well.

## AAVMF 2025.11 stops at once on QEMU's `-cpu max`

Ubuntu 26.04 (AAVMF 2025.11-3ubuntu7.4, QEMU 10.2.1, TCG), on `un-i9`, 2026-12-31, each processor started once up to `BdsDxe`:

| Firmware | `-cpu` | |
|---|---|---|
| 2025.11 | `max`; also `max` without LPA2, without SVE and SME, or without pointer authentication | stops: CPU 0 at 0x5200, the exception vector |
| 2025.11 | `cortex-a72`, `cortex-a710`, `neoverse-n1`, `neoverse-n2`, `neoverse-v1`, `a64fx` | starts |
| 2024.02-2ubuntu0.10, Ubuntu 24.04's | `max` | starts |

- **Unlike the stop above, it happens every time,** and starting the machine once more does not help.
- **The cause was not looked for** beyond the features named in the table.
- **What the suites do:** `scripts/fetch_aavmf.sh` gives them Ubuntu 24.04's firmware where the system's is 2025 or newer (000-KRN-0485).
