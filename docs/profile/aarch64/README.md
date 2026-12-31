# Platform profile `aarch64/QEMU-virt-0`

**Version:** 1.5 (2026-11-29; 1.4 → 1.5: EHCI on PCI through `usb_host`, high-speed devices, full- and low-speed ones handed to a companion controller — 100004-DRV-0067; 1.3 → 1.4: the board from a device tree without ACPI, under AAVMF and U-Boot's UEFI — 100000-PRT-0009; 1.2 → 1.3: pin controllers from the DSDT and SSDTs — issue 206; 1.1 → 1.2: USB keyboards, mice and tablets through `usb_host` and `usb_hid` — issue 164; no console UART or RTC at `virt`'s addresses on other boards — issue 205; 1.0 → 1.1: the board's layout from ACPI, RAM and devices above 4 GiB, GICv2, NVMe — issue 205) · **Constitution:** [v1.6](../../../constitution/EN/MIND_CORE_Constitution_v1.6.md), stage 0 · **Roadmap:** track H (issues 201–205)

This is the second platform of MIND Core. It shares the kernel's generic part, every service's source and the system-call interface with [`x86-64/QEMU-0`](../README.md); what differs is the architecture layer (`kernel/src/arch/aarch64/`, `libmind/src/arch/aarch64.rs`), the bootloader's few architecture lines and the devices. Like the x86 profile it states what the implementation is, guarantees and does not claim (MC-12.1, MC-12.3), for the code of the commit that contains it; a change that alters a statement here updates it in the same commit (MC-12.9). Where this profile says nothing, the x86 profile's statement holds unchanged: its [conformance table](../README.md#conformance), [kernel objects](../kernel-objects.md), [clocks](../clocks.md), [bootstrap](../bootstrap.md) and [memory transfers](../README.md#memory-transfers-appendix-b2).

| Document | Content |
|---|---|
| [tcb.md](tcb.md) | The trusted computing base: what differs from x86 (GIC, ITS, firmware, ACPI tables, PSCI, the VirtIO drivers) |
| [threat-model.md](threat-model.md) | Assets, adversaries and faults as on x86, and the differences |
| [evidence.md](evidence.md) | Which tests on `virt` support which statement |

## Building and running

```bash
ARCH=aarch64 ./02_build.sh            # or scripts/build_aarch64.sh [--fixtures]: aarch64_root/
./03_run_qemu_aarch64.sh              # the shell on this terminal, the screen in a window
python3 tests/aarch64_smoke.py        # boot and fault containment (after --fixtures)
python3 tests/qemu_smoke.py --arch aarch64   # normal, shell, vfs, net, tls, busy, smp
```

Needs the Rust targets of `rust-toolchain.toml`, `qemu-system-aarch64`, AAVMF and the iPXE ROMs (Debian/Ubuntu: `qemu-system-arm qemu-efi-aarch64 ipxe-qemu`); the vfs suite needs `dosfstools` and `mtools`. CI: the `aarch64` jobs of `.github/workflows/ci.yml`.

## Machine

QEMU `virt,gic-version=3,highmem=off`, `-cpu max`, `-smp 4`, 512 MiB, AAVMF (EDK2) firmware, a `ramfb` display for the firmware's graphics output, and VirtIO PCI devices: the boot disk on `virtio-blk`, `virtio-net`, `virtio-keyboard` and `virtio-tablet`. `highmem=off` keeps the PCIe ECAM below 4 GiB, inside the kernel's identity map; with it above, the kernel reports `PCI: ECAM ABOVE 4 GIB, NOT USED` and runs without PCI.

The kernel reads the machine's layout from ACPI (`arch/aarch64/board.rs`, printed as `MIND CORE KERNEL: BOARD …`): the ECAM from the MCFG; the CPUs (MPIDRs), the GIC's version and addresses (distributor, redistributors — each CPU finds its own by its affinity in `GICR_TYPER` — or GICv2 CPU interface, ITS or GICv2m frame) from the MADT; the console UART and its interrupt from the SPCR; the virtual timer's PPI from the GTDT; PSCI's conduit (HVC or SMC) from the FADT. Only the PL031 stays at `virt`'s address (`0x0901_0000`, SPI 2): it is not in ACPI's static tables. `virt`'s values are the defaults: GICv3 at `0x0800_0000`, ITS at `0x0808_0000`, redistributors from `0x080A_0000`, PL011 at `0x0900_0000` (SPI 1).

Without ACPI (`virt,acpi=off`, as a board with only a device tree), the firmware hands over a flattened device tree. The bootloader passes its address in `BootInfo.device_tree` (210-KRN-0029), and the kernel reads the same record from it (100000-PRT-0009, `common/fdt.rs` and `arch/aarch64/devicetree.rs`, printed as `MIND CORE KERNEL: BOARD FROM THE DEVICE TREE: …`): the GIC (`arm,gic-400`, `arm,cortex-a15-gic` and their kind: distributor, CPU interface, GICv2m frame; `arm,gic-v3`: distributor, the first redistributor, the ITS), the virtual timer's PPI (`arm,armv8-timer`), the CPUs PSCI starts (`reg` as the MPIDR, `enable-method = "psci"`) and PSCI's conduit (`/psci`, 0.2 or later), the console `/chosen`'s `stdout-path` names (a PL011, or a 16550 in memory with its register shift and width), a PL031, a generic ECAM, and the reserved ranges (the reservation block and `/reserved-memory`), which the frame pool leaves out. Under a GICv2 each CPU reads its own interface number from the distributor (`GICD_ITARGETSR0`), as the tree names none. A 16550 console carries the kernel's and the loader's lines only: the shell's console drives a PL011, so a 16550 is not lent to it (100000-PRT-0010). The loader's own line comes from the SPCR or the tree too, never from a fixed address. Tested on QEMU `virt,acpi=off` with AAVMF (GICv3, suite `devicetree`) and with U-Boot 2025.10's UEFI (GICv2, four Cortex-A53, the group `aarch64: the board from a device tree, under U-Boot` with the suites `normal` and `smp`, as Tow-Boot gives the PinePhone): both boot to the shell with every CPU online. A Cortex-A53 has no RNDR, so there keystore makes no device key. A timer node that names the A64's counter erratum (`allwinner,erratum-unknown1`) turns on the kernel's retry of each counter read while its low 9 bits are all ones or all zeros, as Linux does (100000-PRT-0012); it has run on QEMU with such a tree only, whose counter has no fault. A 16550 has run on no platform yet (QEMU's `virt` has only a PL011); the PinePhone's tree is read in host tests only. The board-specific A733 observation below is separate from these QEMU configurations (MC-12.1).

The vendor A733 tree has additional decoding support (205-KRN-0340): an explicit `allwinner,sunxi-wakeupgen` parent directly below the GIC forwards three-cell SPIs only; `allwinner,uart-v100` uses 32-bit DesignWare registers at stride four. When neither console property exists, `serial0` is the logged fallback; a malformed, disabled or unsupported explicit console is never replaced by it. `allwinner,wdt-v103` selects its own watchdog offsets and CFG/MODE write key, not the A31 layout. Synthetic host fixtures and register models cover these cases. On 2026-12-10 the maintainer observed `MIND>` on the Orange Pi 4 Pro HDMI output, followed by recovery into Ubuntu with the watchdog-test image; the [board record](../../boards/orangepi4pro-a733-bringup.md#observed-mind-shell--2026-12-10-1732-utc) pins that configuration. No native UART trace, all-CPU check or peripheral-interrupt validation is inferred from the screen. Linux NVMe-root boot remains separate evidence. Register references and pending hardware checks are in [the task](../../../issues/205-KRN-0340-a733s-device-tree-in-the-kernel.md).

The experimental A733 DWC3 path (205-KRN-0343, 205-DRV-0136) lends only its exact device-tree register range and retained DMA to `usb_host`, which polls. It depends on the PRT-0021 firmware variant retaining trained PHYs and clocks after a bounded controller halt; init checks that halt before first use and before clearing DMA on restart. Firmware PHY/clock setup is part of this path's TCB. Register-model and synthetic-tree tests cover refusal/timeout behavior. Two short native trials on 2026-12-10 enumerated CH340 and answered Effector hello/log; one ran shell commands before and after restarting usb_host, with all eight CPUs reported online. The [board record](../../boards/orangepi4pro-a733-bringup.md#native-usb-console-and-eight-cpus--2026-12-10-20022013-utc) pins that image and firmware. A subsequent normal-kernel run captured physical disconnect/re-enumeration and successful commands afterwards, plus 60/60 console/log requests over 94 seconds. Those first Live images lacked a writable link directory. This does not extend the QEMU profile's guarantees to A733. The 2026-12-11 EHCI candidate also qualifies the exact A733 USB2 node pairs and stops both EHCI and its OHCI companion before DMA reuse; its retained PHY/clock setup is likewise firmware-dependent. On runtime b94bbd46b both Logitech HID interfaces enumerate, and usb_host replacement preserves shell and wm; the maintainer subsequently confirmed physical keyboard/mouse input and the native aquarium. That runtime required manual UTC initialization in RAM.

Subsequent A733 trials have separate evidence for each build.

- [Trial 6](../../boards/orangepi4pro-a733-bringup.md#seven-workers-fault-containment-and-usb-under-load--2026-12-11)
  placed seven busy workers on CPUs 1–7 with the parent on CPU 0.
- [Live transfer](../../../issues/205-MOB-0023-a733-boot-and-device-baseline.md#checked-live-transfer-on-dwc3-and-the-separate-ehci-path--2026-12-12)
  checked a 101,400-byte round trip in RAM on xHCI. CH340 operation
  through the other host controllers remains open.
- [Trial 11](../../../issues/205-MOB-0023-a733-boot-and-device-baseline.md#native-trial-11-on-the-orange-pi-4-pro-2026-12-13)
  at `2787405d717d` obtained UTC from the HYM8563 before Ethernet.
- [Trial 15](../../boards/orangepi4pro-a733-bringup.md#trial-15-with-the-long-running-effector-allowance)
  tested wired Live control with the configured Effector grant.
  The server did not receive a reboot result before its timeout.
  Ubuntu returned. No long-term connectivity, persistent update or
  NPU guarantee follows.

The A733 NPU (178-KRN-0341 part B, 178-DRV-0154) is lent only with link.conf's
`npu-job`, which is off by default. init powers it by a checked list, lends
`a733_npu` its page, its line SPI 65 (205-KRN-0398) and a 1076 KiB pool below
4 GiB, and stops it before a restart. After READY, without the platform
privilege, init stops the DMA through the one page it retains, and the NPU's
clocks and domain stay on; on the board a restart and a kill within a job each
gave the pool back and the service started again (2026-12-30). A stop that does
not take quarantines the NPU and keeps the pool (a model test, not shown on the
board). The service runs the NPU behind page tables of its own (178-DRV-0154):
the core reaches the loaded job's pages of the pool, writes only those of its
tensors (178-DRV-0172, 178-DRV-0183: tables written anew for each job, a model
test) and one page of commands, the tables are out of its reach, and no job starts with them off. On the
board three jobs aimed past those pages were each stopped by the core's MMU
with nothing written (2026-12-30). `a733_npu` writes the tables and holds the
core's registers, so with `npu-job` it stays in the TCB for memory, and no
isolation from the service is claimed (KRN's review, variant (b)).

The A733's video engine (205-KRN-0477, 205-DRV-0186) decodes the cameras' Motion
JPEG. `init` powers it by a checked list and lends `sunxi_ve` the decoder's page,
its line SPI 49 and a 5 MiB pool below 4 GiB; `video_gw` is its one client. The
engine reaches any physical address its registers name, so the service is in the
TCB for memory and no isolation from it is claimed ([tcb.md](tcb.md)). A picture
in work is never cut short: a reset under one hung the whole board under Linux
(2026-12-31). On the board (images AR and AS, bench builds, 2026-12-31) `init`
started the service, and 1076 kills under four cameras' streams, 153 of them with
a picture in work and two with one taken for stuck, hung nothing.

The A733's Wi-Fi (205-KRN-0400, 205-DRV-0141): `init` starts `aic8800` only on the
Orange Pi 4 Pro's exact SDC1 tuple and with the radio's two rails read on at
1.8 V. It gets SDC1's page, a client of `sunxi_i2c#1` that reads three PMIC
registers, a read-only scope of its firmware, `wlan`'s endpoint and, for its
WLAN_REG_ON pulse on PM1 at each start, R_PIO's whole page; no DMA and no
line. That page also reaches PL0 and PL1, the bus of the PMIC that feeds the
board's rails, PL3, the NVMe slot's power, PL10 and PL11, the clock's bus,
and the Bluetooth pins ([hwdocs/aic8800.md](../../../hwdocs/aic8800.md)).
So `aic8800` is trusted for all of R_PIO's pins, and no isolation of them is
claimed ([tcb.md](tcb.md)). Narrowing the grant to PM1's bit is a kernel task
to come (KRN's review of 2026-12-20). The host tests and the board runs
named in 205-DRV-0141 are its evidence, each for its own build.

The A733's analogue sound (205-KRN-0399, 205-DRV-0156): on the exact tuple of the
ES8389 on TWI7, I2S4, the card's wiring and the DMA engine, `init` switches on
the codec's rail (one value of one PMIC register, from one known state), opens
the clocks and pins once a boot and lends `audio_gw` I2S4's page, the DMA
engine's page, a region below 4 GiB and a client for the codec's address. No
line: it polls. The engine has no IOMMU in the tree, so **`audio_gw` and the
engine are in the TCB for memory on this board**, and the engine's page holds
the other channels too ([tcb.md](tcb.md)). Shown on the board on 2026-12-30
for its bench builds (`hwdocs/a733-audio.md`): the digital path both ways, a
restart, a kill while it played and captured. Nobody has listened to the
output yet, and 48 kHz is the only rate.

Variants tested as stand-ins for boards (issue 205): `highmem=on` with 6 GiB (RAM, ACPI tables, the ECAM and 64-bit PCI windows above 4 GiB), `gic-version=2` (a GICv2 with GICv2m, the Raspberry Pi 4's kind of GIC), and the boot disk on NVMe.

The experimental A733 SD path (205-MOB-0025, 205-KRN-0344) binds only the
qualified slot/clock/pin tuple. Firmware-selected clocks, pins and supply
are part of its TCB; init checks five normal RW words before lending only
the SD MMIO page and block endpoint. The v5p3x driver checks its exact
revision and timing, retains the drive/sample delays, and uses bounded
polling PIO with read-only policy by default. Host checks and selected
QEMU regressions pass. The first trial lacked a cable log. On 2026-12-12
two native reads of six sectors matched the Linux SHA-256 values on
`2bbef5eab` and `665cf9bb2`. Physical writes, flush and restart
recovery are still open. See the [qualification record](../../boards/orangepi4pro-a733-mmc.md#later-native-reads-on-2026-12-12).

The A733 thermal path (100004-KRN-0371, 205-DRV-0153) binds `sunxi_ths` only on the qualified `xunlong,orangepi-4-pro` `arm,sun60iw2p1` tuple (`allwinner,sun60iw2p1-ths` at `0x02522000`, page unshared); `init` opens CCU `+0xFE4` and `+0xFC0` by read-first masked writes, reads only SID `+0x244`/`+0x248`/`+0x24C` with mask 0 (keeping the SID node private to `init`), and reads the three CPU clusters' PLL registers at boot with mask 0. On the A733 profile alone, `init` also grants `sunxi_ths` a restart-only lifecycle client (`BADGE_REBOOT`, `SLOT_LIFECYCLE`), making `sunxi_ths` and the THS block part of the A733 availability/reboot TCB ([tcb.md](tcb.md), [bootstrap.md](../bootstrap.md); MC-3.7, MC-3.12): `sunxi_ths` asks `init::reboot` at most once per boot after three consecutive valid readings above the 110 °C critical trip, and never on stale or uncalibrated readings. Passive-trip load limiting remains open (205-KRN-0392). Native [trial 17](../../boards/orangepi4pro-a733-bringup.md) on `22fefb477` verified the five calibrated sensors matching Linux's calibration words on that chip (MC-12.1).

## What the kernel does here

| Mechanism | aarch64 | x86-64 counterpart |
|---|---|---|
| Privilege | Tasks at EL0, the kernel at EL1. A kernel the firmware entered at EL2 (U-Boot's and EDK2's EFI applications where the core has EL2) sets EL2 so that nothing traps there and goes on at EL1, each CPU, before anything relies on EL1 (100004-PRT-0014); the board's line names the EL entered at | ring 3, ring 0 |
| System call | `svc #0`, the same mailbox ABI | `int 0x80` |
| Exceptions | EL1 vector table (`VBAR_EL1`); a per-CPU exception stack (`TPIDR_EL1`) for entries from tasks | IDT, TSS stacks |
| Address spaces | Stage 1, 4 KiB granule, 4 levels, 48-bit TTBR0: L0 entries 0 and 1 the kernel's identity map of the first TiB (EL1 only; RAM from the UEFI memory map normal memory, the rest device memory, in 1 GiB blocks or 2 MiB where a gigabyte holds both), the task window at L0 entry 255 (x86: 512 GiB); user pages `PXN`, data pages `UXN`, code read-only; the generic walk is `kernel/src/paging.rs` | 4-level page tables, NX |
| Interrupts | GICv3, or GICv2 with its CPU interface in memory and SGIs through `GICD_SGIR` (issue 205): SPI 32 + n is device line n (PCI INTA–D of slot s, pin p: line 3 + (s + p − 1) mod 4); MSI-X through the ITS, line 16 + n is LPI 8192 + n (event n of the device's requester ID, collection 0 on CPU 0), or through a GICv2m frame (line 16 + n is the frame's n-th SPI, edge-triggered); SGIs 1–3 for stop, tick and wake between CPUs | 8259 PIC, xAPIC, MSI-X |
| PCI | ECAM from the MCFG, the same enumeration, BARs and MSI-X tables (`kernel/src/pci.rs`; the architecture gives configuration access, the legacy line and the MSI message) | ports `0xCF8`/`0xCFC` |
| Platform devices | Platform nodes (100000-KRN-0171): the device tree's enabled device nodes, or on a board with ACPI the UART, PL031, pin controllers and TPM its tables name; `PLATFORM_MMIO` lends a node's register pages unless another node, RAM or the kernel's own registers share them, `PLATFORM_NODE_IRQ` its lines among SPIs 0–15; `init` gives a PL011 console to the shell, a PL031 to `rtc`, the pin controllers to `gpio`, the TPM to `tpm` (`arch/aarch64/platform.rs`, `common/nodes.rs`); there are no I/O ports | ISA port ranges and lines 1–15 |
| Tick and clock | EL1 virtual timer, 100 Hz, each tick set from the last one (no drift, a late one counted); x86's 1 ms tick is not used here, as it cost an idle QEMU too much host time (000-KRN-0083); `CNTVCT_EL0` at `CNTFRQ_EL0` for the monotonic clock and the uptime in milliseconds; a sleep's or an IPC deadline's end before the next tick has the boot CPU's timer fire then (100004-KRN-0328; timed in QEMU only, `kbench`'s `timer` group) | PIT, TSC |
| FP/SIMD | Enabled for programs (`CPACR_EL1.FPEN`); V0–V31, FPCR and FPSR saved per task in its context record (250-KRN-0056); the kernel is soft-float | x87/SSE/AVX saved per task, with AVX-512 and AMX where the CPU has them (174-KRN-0037) |
| Entropy | `RNDR` when `ID_AA64ISAR0_EL1` lists it; the kernel tells tasks in `BootInfo.cpu_features` (EL0 cannot read ID registers). Without it, the kernel's generator (`RANDOM`, 100000-KRN-0279), seeded from the loader's seed: `EFI_RNG_PROTOCOL`, the tree's `rng-seed`, or the seed file `MIND/RANDOM` the loader renews before each use (tested in QEMU on `cortex-a72`, `seed_check`). Anyone who has read the card can predict a seed from the file alone; a boot with no source has nothing random | `RDRAND`, else the same generator |
| CPUs | The boot CPU and the others the MADT lists (a table of 256; issue 171), started with PSCI `CPU_ON` into a trampoline that turns on the MMU with the boot CPU's MAIR, TCR, TTBR0 and SCTLR (its record and code cleaned to memory first); each has its exception stack and redistributor. The boot CPU's virtual timer ticks; the others get the tick as an SGI | INIT-SIPI-SIPI, local APIC timer IPIs |
| TLB | No invalidation when entries are made valid where none were: ARMv8 caches no translation that faults, so `DSB ISHST; ISB` is enough, and a new table's zeroed page is made visible to the walker before an entry points to it. A removed range is invalidated with `TLBI VAAE1IS` per page, broadcast to every CPU at every level, up to 64 pages; a larger range, and any change of an entry that stays valid, with `TLBI VMALLE1IS`. No IPIs. A space live on another CPU is still waited for until that CPU switched away (MC-3.6) (100004-KRN-0327) | reload of CR3 |
| Reset and power off | PSCI `SYSTEM_RESET` and `SYSTEM_OFF` (`reboot`, `reboot --off`) | ACPI reset register, 0xCF9, 8042; no power off yet |
| Console | PL011: the kernel's lines, and every task's log until the shell gets the PL011 (`mind::dev::Uart`), then the shell's console as on COM1 | COM1, the shell |
| Instruction cache | Invalidated after the kernel writes program images and the exit page | coherent |

## Programs

The same sources, built for `aarch64-unknown-none-softfloat` as static PIEs with 4 KiB segments (`.cargo/config.toml` of each program); the loaders accept `R_AARCH64_RELATIVE`. `scripts/build_aarch64.sh` builds the bootloader and every crate of `02_build.sh` except the ISA drivers (`ata`, `ps2_kbd`), into `aarch64_root/`; `virtio_net` without its legacy (port I/O) interface. The bootloader leaves out the boot images it does not find, and init reports them as `NOT STARTED: NO IMAGE`.

## Devices and their services

| Device | Service | Notes |
|---|---|---|
| virtio-blk (PCI) | `virtio_blk` (both architectures) | the boot disk; modern interface, requests polled; vfs mounts FAT from it (`FROM VIRTIO`) |
| NVMe (PCI) | `nvme` (both architectures, issue 205) | a boot disk on NVMe (`FROM NVME`), as boards and servers have |
| virtio-net (PCI) | `virtio_net` | modern interface, MSI-X through the ITS (INTx without it) |
| xHCI (PCI) with USB keyboards, mice, tablets, hubs, mass storage | `usb_host`, `usb_hid`, `usb_storage` (both architectures, issue 164) | devices behind USB 2 hubs, plugged in and out at run time; the keyboard service is `usb_hid`'s when there is no VirtIO keyboard; the boards' only keyboards |
| EHCI (PCI) with high-speed USB keyboards, sticks and hubs | `usb_host`, `usb_hid`, `usb_storage` (both architectures; 211-DRV-0004, 100004-DRV-0067) | beside an xHCI only, as `init` starts `usb_host` for an xHCI; a full- or low-speed device on a root port is handed to the companion controller where there is one, and no driver here takes it there yet (the OHCI is 100004-DRV-0067's phase 2) |
| virtio-keyboard, virtio-tablet (PCI) | `virtio_input` | up to two devices; keys go through the PS/2 decoder (layouts, Ctrl+Z, the keyboard service `idl/keyboard.wit`), the tablet gives absolute pointer events |
| PL011 | `shell` | its console, as COM1 on x86 |
| Pin controllers (PL061, BCM2711 GPIO) named in the DSDT or SSDTs | `gpio` (issue 207) | the kernel finds them (`MIND CORE KERNEL: PINS …`) and gives their registers to `init` by index; `gpio` serves `idl/gpio.wit`. QEMU `virt` with ACPI has none (its PL061 is replaced by the GED), so `gpio` is tested on the host only and has not run on hardware |
| PL031 | `rtc` | seconds since 1970, UTC |
| ramfb | `compositor` | the firmware's GOP framebuffer (800x600) |

## Conformance: differences from x86-64/QEMU-0

| Requirement | Status here | Difference |
|---|---|---|
| MC-1.5 DMA boundary | **not met — declared** | No SMMU is used (QEMU `virt` has none unless `iommu=smmuv3`): `virtio_blk`, `nvme`, `ahci`, `virtio_net`, `virtio_input`, `usb_host` and their devices can read and write all physical memory and are in the TCB of every memory guarantee. Unlike x86 the ITS keys each MSI by the device's requester ID, so a device can raise only the LPIs mapped for its own events; this does not help against DMA. |
| MC-2.6 transfer modes | as on x86 | `block.attach` also goes to `virtio_blk` (the same SHARE_RW adapter). |
| MC-5.1–5.5 budgets | as on x86 | Evidence: `busy` and `smp` suites on four CPUs. |
| MC-5.6 explicit clocks | met (measurement) | The generic timer's virtual count; calendar time from the PL031 (`rtc`), seconds since 1970 in UTC. |
| MC-6.1, 6.2 fault containment | met (EL0) | A task's synchronous exception (any exception class from EL0) ends only it; evidence: `aarch64_smoke.py` (kernel read, code write, stack execution, undefined instruction). A kernel exception halts the system. |
| MC-6.4–6.9 supervision: a frozen machine | partial (code; not tested on a board) | The Allwinner A31's watchdog, which the A64, the H5 and the H616 name in their device trees (`allwinner,sun6i-a31-wdt`), is the kernel's own (100004-PRT-0015): armed with the tick to reset the whole system 16 s after the boot CPU's tick stops (its longest interval; x86's is 30 s), fed every second, and stopped before a halt the kernel chose, a reboot and a power-off; no task is lent its page. The boot line names it, or says there is none: QEMU's `virt` has none, nor does a board with ACPI here. Evidence: host tests against a model of its registers (`tests/sunxi_watchdog_host.rs`) and of the H5's, H618's and PinePhone's trees (`tests/fdt_host.rs`); no board has yet been seen restarted by it. Not done: telling the next boot that the watchdog restarted the last run (the SoC keeps no status across its reset). |
| MC-6.10–6.12 checkpoints | partial | As on x86: the checkpoint format 3 and protocol of `mind::checkpoint`, with the pilot `tally` (contract 4), its operation IDs, messages between its components (313-STO-0030), a move through a copy (313-STO-0033) and a publication left pending reconciled by asking the store (313-STO-0036). Evidence: `store` suite on `virt`. |
| MC-10.5 side channels | not claimed | As on x86; no speculation barriers. The kernel reaches task memory through its identity map only, and turns on PAN where the core has it (000-KRN-0039; the boot line says `PROTECTION: PXN PAN`, which the `smp` suite requires under `-cpu max`). The ARMv8.0 cores have no PAN: on a Cortex-A53, the PinePhone's core, the line says `PROTECTION: PXN`, and the group under U-Boot requires that. |
| Article 4 storage | partial | As on x86: the block store runs at boot over `ramdisk#1`, or over a partition of its own through window 1 of its driver (307-KRN-0177; tested in QEMU on the USB stick's partition and on an NVMe and an AHCI partition, 307-STO-0044), with names that keep their history and can be removed, commits of several names, pins, quotas per owner and collection by reachability; its records are sealed (308-STO-0021), a RAM disk's volume key in the clear in its superblock, a store disk's kept by `keystore` and never on the medium (308-STO-0022); memory domains with keys from RNDR, one forgotten and collected (308-STO-0023); a scrub, a damaged chunk found by `blocks scrub` before any read (309-STO-0025); directories as objects and a working tree published by compare-and-swap, through `blocks tree` (311-STO-0027, 0029); copies of named roots in a file, imported back and repairing a damaged chunk (309-STO-0031); copies of chosen names on the second disk `init` lends in QEMU, replying `copied`, a chunk damaged on either disk repaired from the other by a scrub and by a read after a reboot (309-STO-0040); a store whose disk was replaced by a blank one rebuilt from its copy, a name the copy holds incomplete reported and left there (309-STO-0041); a journal checked from its head, also in a memory domain (312-STO-0034); a text index of a journal, told stale after an append and rebuilt equal, also in a memory domain (312-STO-0035); assertions about an object in a journal, one withdrawn, the other still listed after the object was collected, also in a memory domain (312-STO-0038); `storefs` through `fsstep`: two writers, the second told of the conflict and nothing of it published, a writer killed while it held data, a read-only scope refused every change and a writable one confined to its directory (311-STO-0032, 0037). Evidence: `store` and `storefaults` suites on `virt`; `tls` suite's TPM check (`tpm-tis-device`, swtpm) with a store disk: it mounts under the device key TPM A sealed and not under TPM B's. |
| Article 9 boot and update | partial | As on x86: `scripts/build_aarch64.sh` signs `aarch64_root/`, and `BOOTAA64.EFI` checks the manifest's signature and every image it loads (the services built for this platform) before loading. Evidence: every aarch64 suite and `aarch64_smoke.py` boot from signed volumes; the refusal cases run on x86 only. Slots A and B as on x86, tested by `aarch64_smoke.py` (a trial and its confirmation, an unconfirmed trial's fallback, a damaged slot, a torn record, a slot's own loader: 351-UPD-0010). The trust model and what is not met are x86's. |
| FP/SIMD state | met (`virt`) | Every exception entry saves V0–V31, FPCR and FPSR after the frame's words and the exit loads them from the frame it resumes, so a task's vector registers are its own (250-KRN-0056). Evidence: the busy fixture keeps both halves of V8 and V31 and FPCR's rounding mode across preemption, with tasks on the same CPU (`busy` and `smp` suites); `cpus` reports `FPU=FP/SIMD`. Programs are still built soft-float, except those that use the registers themselves. |
| Legacy devices | none | No port I/O, no ISA devices, no legacy VirtIO interface: `ata` and `ps2_kbd` are not built; `audio_gw` starts only with an Allwinner codec (the H5's, the A733's ES8389); `docs/legacy.md` lists nothing for this platform. |

## Not yet

- Boards on hardware: Raspberry Pi 4/5 with the EDK2 port (its xHCI is a VL805 behind a non-standard PCIe root), servers with ACPI; QEMU `sbsa-ref` (its firmware is not packaged) — issue [205](../../../issues/205-aarch64-boards.md). More than 16 CPUs (the kernel's table holds 256; the group `aarch64: 16 CPUs` tests 16), CPU hotplug.
- An SMMU, so the DMA drivers leave the TCB.
- Programs built hard-float (`aarch64-unknown-none`): the kernel saves the state now (250-KRN-0056), the tools track builds its engines so; sound (virtio-snd); `virtio_rng` for machines without RNDR.
- Apple Silicon Macs. Natively: issue [210](../../../issues/210-apple-silicon-native.md), track `APL` (no UEFI or ACPI, the AIC, a spin table, DARTs). In a virtual machine under the Mac's hypervisor (`-accel hvf -cpu host`, [docs/apple-silicon.md](../../apple-silicon.md)): not tested, no evidence (issue [600](../../../issues/600-apple-silicon-mac-vm-host.md)); the evidence of this profile does not carry over to it.

## Evidence

Which tests support which statement: [evidence.md](evidence.md).
