# MIND Core OS — a capability-based microkernel operating system in Rust

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)
![Language: Rust](https://img.shields.io/badge/language-Rust%20(no__std)-orange.svg)
![Platforms: x86_64, aarch64](https://img.shields.io/badge/platforms-x86__64%20%7C%20aarch64-lightgrey.svg)
![Boot: UEFI](https://img.shields.io/badge/boot-UEFI-green.svg)

**MIND Core** is an operating system written from scratch in Rust (`no_std`). It is a capability-based microkernel: every driver and service, the file system and the network stack among them, runs as an isolated user-space task with only the capabilities it was granted. It boots with its own UEFI bootloader on x86_64 and aarch64 (ARM64) and uses every processor (SMP). It runs in QEMU and boots on real hardware, a MacBook Pro among them.

MIND Core — операционная система, написанная с нуля на Rust (`no_std`): микроядро на capabilities, где каждый драйвер и каждая служба, файловая система и сетевой стек в том числе, работают изолированными задачами пространства пользователя и получают только выданные им права. Свой UEFI-загрузчик, x86_64 и aarch64 (ARM64), многопроцессорность (SMP). Работает в QEMU и загружается на реальном железе, в том числе на MacBook Pro.

<p align="center"><img src="docs/media/tour.webp" width="100%" alt="MIND Core in QEMU: the boot, the kernel's self-test, hw, top, then the window manager with fm, clock, top and the shell, and three of its windows full screen"></p>
<p align="center"><sub>In QEMU 8.2 (x86_64, 4 CPUs, a 1920 × 1080 screen; the shell's screens cut at their top left), built from 73b3d33, made by <code>scripts/qemu_scenes.py --scenes tour</code>. A virtual machine, not a real one.</sub></p>

**What is there today**, each part with its tests (details below):

- **Kernel:** capabilities with derivation and revocation, synchronous IPC with lent pages, SMP scheduling with CPU budgets, a 1 ms tick on x86, memory quotas, SMEP, SMAP, UMIP and PAN.
- **Boot and update:** its own UEFI bootloader, a signed boot manifest, A/B slots with a trial boot and fallback, reproducible builds, Secure Boot with our own keys (tested in QEMU).
- **Drivers in user space:** AHCI (SATA), NVMe, VirtIO (block, network, input), xHCI, EHCI and OHCI USB (keyboards, mice, storage, a UVC camera), Intel HDA sound, PS/2, TPM 2.0.
- **Network:** a TCP/IP stack in user space with DHCP and DNS, a TLS 1.3 client, HTTPS downloads, a network policy that grants flows.
- **Effector downloads:** bounded continuation from the gateway-confirmed offset within one command, with whole-digest checks; [implementation and validation status](issues-done/801-EFF-0037-resume-incoming-downloads.done).
- **Storage:** FAT12/16/32 with writes, a content-addressed block store (Merkle DAG), checkpoints.
- **User space:** a shell with its own script language (msh), a window manager, a file manager, an editor, text-to-speech and voice commands, system monitors.
- **Assurance:** a [Constitution](constitution/EN/MIND_CORE_Constitution_v1.6.md) of numbered requirements; QEMU test suites on x86_64 and aarch64; TLA+ models checked with TLC.

**Quick start** (Ubuntu or WSL; details in [How to Build and Run](#how-to-build-and-run)):

```bash
sudo scripts/setup_build_env.sh                     # Ubuntu or WSL: QEMU, OVMF, the tools, Rust's pinned nightly
./02_build.sh && ./03_run_qemu.sh                   # x86_64 in QEMU
ARCH=aarch64 ./02_build.sh && ./03_run_qemu_aarch64.sh   # aarch64 (ARM64) in QEMU
./04_make_usb_image.sh                              # a USB image for real hardware
```

**Pictures and videos** of the system, in QEMU and on real machines, and how they are made: [docs/media.md](docs/media.md) (Russian: [docs/media_RU.md](docs/media_RU.md)).

### Why "MIND Core"

The Minds of the Culture's spaceships — the ultra-powerful AIs controlling General Contact Units and Orbitals — must reside somewhere. No matter how multidimensional and advanced their hardware substrate may be, at a fundamental level, any computing architecture needs two basic things to wake up and become self-aware: a bootloader and an operating system.

Before a Mind can simulate pocket universes, juggle hyperspace vectors, or conduct delicate diplomatic games on behalf of an entire civilization, it requires a reliable and predictable foundation. It is time to start building it.

This repository is the first step toward creating a substrate-independent environment for future Minds. We are starting right now, from the very lowest level of hardware reality.

Every Mind needs its first processor tick. We are providing exactly that.


### Goals and Architecture

* **Substrate Initialization (Bootloader):** Direct interaction with UEFI, seizing control of the bare metal, and preparing physical memory.
* **Kernel:** The basic reality dispatcher. Handling hardware interrupts, system calls, and preemptive multitasking.
* **Isolated Environment (Userspace):** A space for the genesis and parallel execution of high-level processes and future cognitive functions.

The normative requirements are in the [Constitution v1.6](constitution/EN/MIND_CORE_Constitution_v1.6.md) and [RFC 001 Marain v0.4](constitution/EN/RFC_001_Marain_v0.4.md) (Russian texts in [constitution/RU](constitution/RU), index in [constitution/README.md](constitution/README.md)); the order of work, current gaps and the point from which parts can be developed in parallel are in [ROADMAP.md](ROADMAP.md) ([Russian](ROADMAP_RU.md)); what the implementation guarantees and under which assumptions is in the platform profile [docs/profile](docs/profile/README.md); system calls, `libmind` and service interfaces are in [docs/api](docs/api/README.md); the storage format of track B (content identifiers, the block store, objects as a Merkle-DAG) is in [docs/storage](docs/storage/README.md); legacy hardware support, how `init` reports it at boot and how to drop it is in [docs/legacy.md](docs/legacy.md). Near-term work items are in [issues/](issues/README.md) (finished ones in [issues-done/](issues-done), ones that need a person in [issues-human/](issues-human/README.md)); background analyses are in [knowledge/](knowledge). The plan for system tools (file manager, editor, `top`, memory map, load monitor and others) is in [docs/tools](docs/tools/README.md) ([Russian](docs/tools/README_RU.md)). The plan for voice — speaking, listening and acting on what was heard — is in [docs/voice](docs/voice/README.md) ([Russian](docs/voice/README_RU.md)).

**Repositories.** Development happens here. [mind-core-os](https://github.com/NikolayUvarov/mind-core-os) is the showcase, a copy of this repository's `main` under the OS's own name, refreshed when something changed: by the maintainer with `./06_sync_showcase.sh` (Windows: `06_sync_showcase_windows.ps1`), or at most every 48 hours by a workflow given a token (`scripts/mirror_showcase.sh`). [mind-core](https://github.com/NikolayUvarov/mind-core) is for the Mind itself, the intelligence module.

The work runs in parallel **tracks** (kernel, porting, network, tools, drivers, storage, update, Marain, assurance, Apple Silicon, …). The registry of tracks — their codes, task numbers `NNN-TRK-MMMM`, ranges, owners and which are open to take, in parallel with the others — is [TRACKS.md](TRACKS.md).


---

### Current Runtime

The UEFI bootloader loads the kernel and only the system service images (`BOOT_FILES` in `common/abi.rs`) from the FAT filesystem it was loaded from, each checked against the volume's signed manifest ([docs/update](docs/update/README.md)); on a volume with boot records it loads them from slot A or B, with a trial and a fallback ([slots.md](docs/update/slots.md)), enumerates enabled CPUs through UEFI MP Services, and reserves a 64 MiB runtime heap, a BSP stack, and a low-memory AP bootstrap page. The kernel takes over after ExitBootServices and starts exactly one program in ring 3, `init`, which holds the bootstrap authority and starts the other services, including the command shell. Applications are not kept in memory: the `loader` service reads them from the boot disk through `vfs_server` when they are started.

* **Toolchain:** Pure Rust (`no_std`, `no_main`), utilizing `naked_functions` and `abi_x86_interrupt`, compiled for `x86_64-unknown-none` and `x86_64-unknown-uefi` targets. Programs use the `libmind` SDK.
* **Memory and privilege:** Every task runs in ring 3 with IOPL=0 and a private four-level page table/CR3. Each `RUN` creates a fresh ELF image, 64 KiB user stack with unmapped guard pages, syscall mailbox, input/log queues, and (for applications) a screen buffer. Code is RX; writable data, stack, mailbox and screen are NX. The kernel's supervisor mappings are inaccessible to tasks.
* **Capabilities:** Each task starts with 110 capability slots (`CAP_SLOTS`); the table grows on demand up to 4096 (issue 171). A capability names an IPC endpoint (with read/write/grant/keep rights), a shared memory block (read/write/grant rights), a DMA region, device registers (MMIO, mapped uncached), an I/O port range, an interrupt line, or a privilege (input, display, spawn, process control, platform). Drivers receive only the capabilities for their device; applications receive send-only endpoints of the RTC, VFS, audio, loader and TTS services. Every capability a task has was granted explicitly by its spawner (`init` for services, `loader` for applications). Capabilities are named by 64-bit handles `slot | generation << 24` (a 32-bit generation; issue 172): slots 1–35 are fixed by convention (generation 0), slots the kernel hands out (from 36, `SLOT_DYNAMIC`) get a new generation when freed, so a stale handle is rejected instead of naming a newer capability. Every capability has a parent: a copy (IPC transfer, spawn grant) or a `CAP_MINT` (narrower endpoint rights, a port sub-range or a page-aligned memory/DMA/MMIO sub-range) is a child of its source, a move (`CAP_TRANSFER_MOVE`, `GRANT_MOVE`) keeps it and empties the source slot. `CAP_REVOKE` removes every descendant from every task, including one waiting in a blocked send, and returns how many were removed; the holder keeps its own capability. A memory capability without the write right maps read-only; mappings made from a revoked memory, DMA or MMIO capability are removed, and when the holder runs on another CPU `CAP_REVOKE` returns only after that CPU has switched address space (a lease ends at a defined point). `MEM_DETACH` turns a heap block nobody else refers to into a memory object: the pages leave the caller's address space and the capability (read/write, no grant) can only be moved — copying a writable memory capability needs the grant right — or minted read-only. `CAP_INFO` reports a memory range as *sealed* when no writable capability, writable mapping or DMA region overlaps it, so a reader can check that nobody writes while it reads (`SHARE_RO`).
* **Dynamic program memory:** Syscalls 8/9 allocate and free zeroed private page blocks (RW+NX, trailing guard page; up to 64 blocks). Task memory — images, stacks, screens, heap blocks and memory objects, and each task's kernel structures (its record, pages, page tables and capability table, charged to its spawner: 171-KRN-0032) — comes from a frame pool over the free RAM of the firmware map, not from the kernel's 64 MiB arena. Private memory is limited by a memory quota delegated at `SPAWN` (16 MiB by default; a program asks for more with `mind::request!(…, memory: MiB)`), charged to the task and to every spawner above it. Mapped shared memory has its own 256 MiB limit. The test program `memtest` takes 128 MiB of heap and shares a 64 MiB sealed object between two tasks (issue 150). Memory that another task still maps or holds by capability is retained by the kernel until the last reference is gone, so freeing, exiting or killing an owner cannot leave a dangling mapping.
* **CPU configuration:** The QEMU launchers expose four cores. The kernel starts APs itself with INIT/SIPI and uses every enabled processor of the ACPI MADT (local APIC and x2APIC entries) whose APIC ID is below 255, up to 255 CPUs (issue 171). Where the firmware left the local APIC in x2APIC mode, the kernel drives it in that mode (211-PRT-0002; CI group "x86: x2APIC"). On aarch64 the kernel takes up to 256 CPUs. An idle CPU gets no timer tick, only a wake IPI when one of its tasks is ready. Each CPU has its own GDT, TSS, interrupt-entry stack, idle stack, and double-fault/NMI stacks. `cpus` reports actual online CPUs and interrupt counters.
* **Scheduling:** New applications are assigned to the CPU with the fewest applications and remain pinned there. Round-robin scheduling on each CPU preserves GPRs and x87/SSE state. The BSP takes a 1 ms tick from its LAPIC timer, measured at boot on the ACPI PM timer (from the PIT through the 8259 and LAPIC ExtINT where there is no PM timer), for the clock, sleeps and IPC timeouts; every tenth tick ends a 10 ms time slice and goes as a scheduling IPI to the APs that run a task. A spinlock with local interrupts disabled serializes scheduler/syscall work. Idle CPUs use `HLT`; a CPU that sleeps while one of its tasks becomes ready (an IPC reply, an IRQ) gets a wake IPI instead of waiting for its next tick. The BSP idle loop reclaims exited tasks once no CPU runs them.
* **System calls and faults:** The DPL-3 `int 0x80` gate is the only user entry into kernel services. Every buffer pointer is checked against the calling task's user mappings. User exceptions terminate that task and appear in `faults`; a kernel exception remains fatal.

### System services

The kernel contains no list of services and no per-service capability table. It starts boot image 0, `init`, with its own endpoint and two privileges: **platform** (mint capabilities over resources the kernel has validated — legacy port ranges, IRQ lines, PCI BARs and IRQs from the kernel's enumeration, the framebuffer, DMA regions, privileges) and **spawn**. That is the whole bootstrap authority; `init` then starts the other boot images in `BOOT_SERVICES` order (`common/abi.rs`), each with exactly the capabilities listed below (`SPAWN` with a grant list), and keeps DMA regions across driver restarts. Endpoints have no global numbers: `init` creates one per service and keeps only a *keeper* capability (`CAP_KEEP`: may mint receive rights, cannot receive itself); the server gets a receive child, clients get write/grant children (copies of the keeper narrowed at spawn, or minted with a badge). A restarted service gets a new receive child of the same endpoint, so clients granted earlier reach it again; while no server runs their calls fail with `ERR_PEER`. `ahci`, `usb_host` (an xHCI, an EHCI or an OHCI, a board's EHCI node among them, 100004-KRN-0302 and 100004-KRN-0308; and with it `usb_storage` and `usb_hid`), `virtio_blk`, `nvme`, `virtio_input`, `virtio_net`, `rtl8168`, `rtw89_wifi` and `bcm_wifi` start only when `init` finds their device (`DEVICE_FIND`), `wlan` only when a radio runs, and `ps2_kbd` only when the machine has a PS/2 controller (its status port does not read 0xFF: Intel Macs and many newer machines have none), so later PIDs depend on the machine. Services cannot be brought to the foreground (except the shell) and each runs once. `init` supervises them: the kernel sends it an exit notice when one ends (`TASK_WATCH`), and it restarts the service at most three times in 60 s, then quarantines it (`[INIT] <name> QUARANTINED`) until the operator types `RUN <service> &`, which also resets the budget; `svc` stops, starts and restarts services through `init`'s lifecycle requests (`idl/init.wit` 1.1). A send still queued for the dead instance fails with `ERR_PEER` rather than reaching the new one. If `init` itself ends, the kernel halts the system. Before restarting a driver, `init` stops its device (no decoding, no DMA) and clears its DMA region; the VFS's block client notices the new driver instance by its PID and attaches its buffer again. `init` gives up the platform privilege before `READY` and restarts services only with the capabilities it handed out at their first start. The shell's `quotas` command shows each task's task and endpoint quota (used/limit), and `stat <class> [pid]` prints the kernel statistics of `STAT` (tasks with run time and IPC counts, CPUs with busy/idle time, the kernel arena by category, the physical layout, a task's address space and capabilities, endpoints, IRQ lines, PCI devices). Scheduling has two bands — `init` and the services before applications — and per-task CPU budgets per period (`SCHED_SET`, shell command `budget <pid> <ms> <period ms>`), enforced at the end of each 10 ms time slice. Statistics need only the observe privilege (`CAP_KIND_OBSERVE`); reading other tasks' output, kill and focus stay with process control.

| Service | Capabilities (granted by init) | Role |
|---|---|---|
| `init` | own endpoint, platform and spawn privileges (from the kernel), process control (minted for itself) | service policy; the lifecycle of services and applications (`idl/init.wit` 1.1: list, start, stop, restart, stop an application) |
| `logd` | service endpoint, observe privilege | the system log (`idl/log.wit`): 2048 records of up to 200 bytes in a ring of about 500 KiB, the kernel's own lines copied in by init at boot (800-KRN-0128), each stamped with the time it arrived and the sender's PID and task name (from IPC and the kernel's task records, never from the text); at most 64 records a second per sender but init, the rest refused and counted; reading needs the read badge (the shell, vfs_server, link) |
| `rtc` | service endpoint, ports 0x70–0x71 (aarch64: the PL031's registers, or an Allwinner RTC's with its node's compatible string as the argument) | CMOS clock, or the PL031 on aarch64 `virt`, or the H5's or the H616's own RTC (100004-MOB-0016; `init` starts it on their node, the H5's page whole with the R_INTC that shares it, 100004-KRN-0312), or with no device a clock in memory, none until set and lost at a restart (`init` starts it so on aarch64 with no RTC node); serves `idl/rtc.wit` (seconds since midnight and days since 2000-01-01, UTC; the time zone the clocks show, 1.3) |
| `ps2_kbd` | ports 0x60, 0x64, IRQ 1 and 12, input | PS/2 keyboard → key events, and the PS/2 mouse → pointer events (buttons, movement, wheel) for the focused task if it asked for them (`mind::input::pointer`, issue 156); (modifiers, F-keys, navigation keys, US/Russian layout) for the focused task; serves `idl/keyboard.wit` (layout and switch key) to the shell's `keymap` |
| `virtio_input` | service endpoint, the BARs and MSI-X vectors (or IRQs) of up to two VirtIO input devices, 24 KiB DMA, input | QEMU's tablet (`-device virtio-tablet-pci`) → absolute pointer events: where the host's pointer is, as a share of the screen (issue 161), so the system's pointer follows it; a VirtIO mouse → movement; a VirtIO keyboard (issue 202) → keys through the PS/2 decoder, and the keyboard service (`idl/keyboard.wit`) where there is no `ps2_kbd`. Exits when there is no such device |
| `compositor` | GOP framebuffer, display | copies changed pixels of the focused screen to the framebuffer; serves `idl/display.wit` (the mode, a sealed read-only copy of the screen) to the shell's `screenshot`; on the H5 it draws into a flipping driver's back buffers instead (`display.wit` 1.6, 100004-KRN-0323) |
| `ata` | service endpoint, ports 0x1F0–0x1F7, 0x3F6 | primary IDE channel, PIO LBA28 |
| `ahci` | service endpoint, ABAR (MMIO), 128 KiB DMA | the SATA disk the system was started from, else the first, on an AHCI controller (class 01:06:01) |
| `usb_host` | service endpoint, xHCI BAR0 (MMIO), 1 MiB DMA; a second xHCI's BAR0 and 1 MiB DMA; a PCI OHCI's BAR0 and 96 KiB DMA | the xHCI controllers (0C:03:30, issue 164): the first, and a second one in PCI order (213-DRV-0048, granted by `init` in 213-KRN-0099), whose log lines begin `XHCI 1:`; devices on its ports and behind USB 2 hubs, found as they come and go; serves `idl/usb.wit` to the class drivers, each of which claims only interfaces of the class its badge names (HID, mass storage, video) and moves data through a buffer it lends. On xHCI it streams the isochronous endpoints of a selected setting both ways (`usb.wit` 1.5 `isochronous-out`, 000-DRV-0073: a USB audio device, with its feedback endpoint), and keeps a bulk IN endpoint polled with up to 32 page-sized transfers queued, taken by `isochronous` (`usb.wit` 1.6 `bulk-stream`, 158-DRV-0082: two bulk cameras at once). On EHCI it also streams one high-speed device's isochronous IN endpoint through a ring of iTDs (`usb.wit` 1.2 `select` and `isochronous`, issue 158: a camera). Up to four EHCIs, PCI ones first, then a board's nodes (the Orange Pi Zero Plus 2 with its expansion board has three, 100004-MOB-0019), each with its own 904 KiB DMA region in `mind::usb::EHCI`'s slots. An Allwinner board's EHCI node comes with its OHCI companion in the same lent page, which takes the full- and low-speed devices EHCI hands over, the last 96 KiB of the EHCI's DMA region its own (100004-DRV-0067); a PCI OHCI (0C:03:10), alone or an EHCI's companion, is driven from `mind::usb::OHCI`'s slots: its BAR0 and 96 KiB of DMA, granted by `init` (100004-KRN-0308). On Intel 7–9 series chipsets the kernel first moves the USB ports from EHCI to the xHCI controller |
| `usb_storage` | service endpoint, a `usb_host` client with the storage badge | the USB disk the system was started from, else the first with a medium (Bulk-Only, SCSI); after a `usb_host` restart it claims the interface again and repeats the command |
| `usb_hid` | service endpoint, a `usb_host` client with the HID badge, input | USB keyboards (boot protocol → PS/2 set 1 codes for the shared decoder, with key repeat done by the host; their lights show the decoder's Caps, Num and Scroll Lock, 000-DRV-0070) and mice and tablets (read through their report descriptors, `mind::hid`) → key and pointer events for the focused task; serves the keyboard service (`idl/keyboard.wit`) where there is no PS/2 controller. The [H5 USB glass](docs/boards/orangepi-zero-plus2-h5.md#expansion-hub-and-touchscreen-2026-12-29) maps the primary touch to an absolute pointer. Devices may be plugged in and out. A MacBook's trackpad (211-DRV-0018) goes by the user's settings in `data/input/trackpad.conf`, read through a read-only scope at start and every 2 s (700-BLT-0014) |
| `virtio_blk` | service endpoint, the BAR of a VirtIO block device's modern interface, 128 KiB DMA | first VirtIO disk (issue 202): the boot disk on aarch64 `virt`; requests polled; absent without the device |
| `nvme` | service endpoint, an NVMe controller's registers (BAR0), 128 KiB DMA | the first namespace of the first NVMe controller (class 01:08:02, issue 205): admin and one I/O queue pair, commands polled, 512-byte sectors; absent without the device. `qemu_smoke.py --disk nvme` boots from it on both architectures. On the A733, init defaults to `read-only` and keeps the controller private even with `nvme-write`. The experimental [retained PCIe path](issues/205-KRN-0375-the-a733s-pcie-configuration-reads.md) requires an idle controller, which the loader's stop leaves; it was read on the board once, on 2026-12-16, by an earlier build |
| `sunxi_mmc` | service endpoint, the registers of the first Allwinner SD/MMC controller's device-tree node | the SD card in an Allwinner board's slot (100004-MOB-0005, granted by `init` in 100004-KRN-0299): the FIFO by the CPU, polled, the card set up again from U-Boot's clocks; read-only unless `link.conf` has the word `mmc-write`; `block.kind` 7 (`MMC`); absent without the node. An `-emmc` node's device (the H5's mmc2) it identifies and only reads, whatever its arguments, through a guard that lets no command that writes through (100004-MOB-0005); `init` starts no instance for it yet. The experimental A733 binding requires its exact retained profile ([qualification](docs/boards/orangepi4pro-a733-mmc.md)); it does not select the radio's SDIO. The same image drives an SDHCI host by the buffer port, polled, when `init` names one (100005-DRV-0146): the JLQ JR510's microSD host (`jlq,sdhci-jlq`, only at 0x34456000, its card clock top_crg's divider when init lends that page in `SLOT_DEV1`, else its own divider of the clock U-Boot left) and a PCI SDHCI (`mind,sdhci-pci`); init names the JLQ host on the POCO C40, the microSD host's page alone, bound on its exact tuple, with no top_crg page (100005-KRN-0361), and no PCI SDHCI yet; the phone's eMMC host is never lent |
| `bcm_fmac` | service endpoint (`idl/wlanfm.wit` for `wlan`, 100004-KRN-0318), the registers of the H5's second SD/MMC controller's device-tree node (mmc1), a reader of `data/firmware/` | the Orange Pi Zero Plus2's Wi-Fi, the AP6212's BCM43430A1 over SDIO (100004-MOB-0015, started by `init` in 100004-KRN-0306): the chip brought up, its firmware's version and MAC address read; once at start the CLM blob loaded, the events a scan and a join need asked for, the radio up and one scan whose networks it says; polled through the FIFO; serves `idl/wlanfm.wit` 1.0 (100004-NET-0103) to the station `wlan` on the endpoint `init` lends it (100004-KRN-0318), WPA2-PSK by the firmware's supplicant with the station's PMK; absent without the node |
| `sun8i_emac` | service endpoint, the registers of the Zero 3's EMAC node, a DMA region below 4 GiB | the Orange Pi Zero 3's Gigabit Ethernet (100004-DRV-0120, started by `init` in 100004-KRN-0305 after it opened the EMAC's clocks, reset and pins): `net.wit` 1.3 to `netstack`, polled; absent without the node |
| `sunxi_ir` | service endpoint, the H5's CIR page (shared with R_PIO's registers), the input privilege, `data/input/` read-only | the IR receiver on the Orange Pi Zero's expansion board (100004-DRV-0124, started by `init` in 100004-KRN-0317 after it opened the CIR's clocks, reset and pin): NEC, RC-5 and RC-6 frames, polled, as keys through the input path; a remote's codes in `data/input/ir.conf` |
| `sunxi_display` | service endpoint; on the H5 mixer 0's first 16 KiB, the TCON TV's page and a DMA region of two back buffers | the boards' display engines (100004-DRV-0122, 0125): on the H5 it takes U-Boot's scan-out as it is and flips the layer's address at vertical blank (100004-KRN-0319); `test` (`display-test` in `link.conf`) flips six times to colour bars; the compositor's side (`display.wit` 1.6) is not made yet; on the Zero 3 it lights the HDMI monitor's mode from an 8 MiB region, after `init` opened the display's clocks on nodes the kernel adds (100004-KRN-0320), with `pattern` under `display-test`; there it is no screen of the compositor's yet |
| `sunxi_i2c` | service endpoint; the controller's page of the board's I2C bus: the Zero 3's R_I2C or the H5's TWI0 (100004-KRN-0366) | the Allwinner boards' I2C bus (100004-MOB-0006): `i2c.wit` 1.0 to clients `init` badges for one bus, an address range and an access (`common/sunxi_i2c_clients.rs`), refused by the badge before the controller is touched; polled at 100 kHz, the bus idle after every transfer; on the H5's header bus, which names no chip, it scans 0x08–0x77 once at start as `i2cdetect`'s default does; absent without the bus's exact tuple |
| `axp_pmic` | `sunxi_i2c`'s client badged for 0x36 on R_I2C with a `read` access; its endpoint for `pmic.wit` | the Orange Pi Zero 3's AXP313A PMIC, read only (100004-MOB-0007): its version and its five rails logged at start; `pmic.wit` 1.1 reads of 0x00–0x2F to clients `init` badges (none yet), writes refused |
| `sunxi_spi` | service endpoint; the controller's page of the board's SPI bus: the Zero 3's SPI0 | the Allwinner boards' SPI bus (100004-MOB-0035): `spi.wit` 1.0 to clients `init` badges for one bus, one chip select and an access (`common/sunxi_spi_clients.rs`), refused by the badge before the controller is touched; polled at 1 MHz, the chip select held by hand for one transaction; absent without the bus's exact tuple |
| `spi_nor` | `sunxi_spi`'s client badged for chip select 0 with a flash-read access | the Zero 3's SPI NOR flash, read only (100004-MOB-0035): its JEDEC ID, SFDP header, status and the first 16 KiB's SHA-256 logged at start; no program, erase or write-enable command can reach the chip |
| `spmi_pmic` | service endpoint; the POCO C40's SPMI arbiter: its core, its read-write channels and execution environment 0's observer channels (the interrupt and configuration ranges to no one) | the PMIC arbiter's one owner on the phone (100005-MOB-0030, started by `init` in 100005-KRN-0361 on the exact tuple of the arbiter's node): serves `pmic.wit` to clients `init` badges, each for its registers alone (`common/jr510_pmic.rs`), polled |
| `pmic_keys` | `spmi_pmic`'s client badged for the PON block and GPIO 5, read only; the input privilege | the POCO C40's power and volume keys (100005-DRV-0144): volume keys to the focused program, power as the attention key, polled every 20 ms |
| `nvt_ts` | the POCO C40's ssi1 page and GPIO block page; `data/firmware/novatek/` read-only; the input privilege | the POCO C40's touch panel, a Novatek NT36525B on SPI (100005-DRV-0145, started by `init` in 100005-KRN-0361): its firmware written into the chip from `data/firmware/novatek/` (the maintainer's own file, never in the repository), the first finger as an absolute pointer, a tap a click; polled every 10 ms; absent unless U-Boot opened ssi1's clocks and named the panel |
| `unred` | the flow the policy gives program `unred` (its own lines and a `proxy-only` line's listening grant on loopback); `tls`'s client without a badge when `tls` runs; a read-only scope of `data/unred/` | the proxy of the proxy-only mode (104000-KRN-0359, PRX's `unred`): started only once `data/unred/config.json` is there and a line of the policy names it; in the mode `timed` is not started |
| `i2c_hid` | an Intel LPSS I2C function's BAR0, registers only (no DMA); the input privilege | a HID-over-I2C touch screen, UN-F9B's Goodix GDIX1002 (100006-DRV-0159, started by `init` in 100006-KRN-0417): x86 only, where the DSDT or an SSDT puts GDIX1002 on an I2C bus whose controller's `_ADR` is an LPSS I2C function (8086:54E8 to 54EB); the function out of reset, the device found by its HID descriptor, its report descriptor read, Device Mode set to multi-touch; polled every 10 ms (no interrupt line); the first contact as an absolute pointer with the left button |
| `msgd` | the flow the policy gives program `msgd` (its listening grant); `tls`'s client without a badge; `parse`; a read-only scope of `data/msgd/`; its private state directory in `SLOT_OWN` | MIND Core's `mmp/2` micro-messenger server (950-COM-0017, started by `init` in 950-KRN-0425): started only once `data/msgd/config.json` exists and the policy grants `msgd` a listening port; serves E2EE envelopes and `<= 256 KiB` ciphertext blobs over TLS 1.3 (`keystore` signs handshakes) |
| `a733_npu` | with link.conf's `npu-job` only, off by default: the A733 NPU's register page after `init` powered, reset and clocked it; its line (SPI 65); a 1076 KiB DMA pool below 4 GiB, of which its own page tables give the NPU the loaded job's pages; a service endpoint | the A733's NPU service for `idl/npu.wit` (178-DRV-0154, granted by `init` in 178-KRN-0341); with the word it is in the TCB for memory, as it holds the NPU's registers and writes those tables |
| `sunxi_ve` | on the A733 only: the video engine's decoder page after `init` powered, reset and clocked it; its line (SPI 49); a 5 MiB DMA pool below 4 GiB; a service endpoint | the A733's video engine as a decoder of JPEG pictures for `idl/picture.wit` (205-DRV-0186, granted by `init` in 205-KRN-0477): `video_gw`, its one client, sends it the cameras' Motion JPEG; it is in the TCB for memory, as the engine reaches the addresses the service gives it |
| `ramdisk` | service endpoint | an 8 MiB block device in its own memory: the RAM disk `ram:` |
| `ramdisk#1` | service endpoint | a second instance: the block store's own 8 MiB disk (300-KRN-0001) |
| `vfs_server` | service endpoint, write-badged clients of the running block drivers and of `ramdisk`, an `rtc` client | mounts the boot disk and `ram:` (FAT12/16/32) and serves files and directories through handles (`idl/vfs.wit`), writing included |
| `usb_serial` | service endpoint, a `usb_host` client with the serial badge | USB serial converters (FTDI FT232, WCH CH340) as a byte stream for `link` (800-LNK-0002). Started whenever `usb_host` runs, with or without `link.conf` (801-KRN-0247) |
| `link` | `usb_serial`'s client, a `vfs_server` client confined to `data/link/`, a log reader, an application's `loader` client | the MIND Core end of MIND Link (800-LNK-0003): files to and from `data/link/` and the system log, from the kernel's first lines, to another machine's `mindlink` over a USB serial converter. Started only with `link.conf` at the boot volume's root, right after `vfs_server` (800-KRN-0128) |
| `blockstore` | service endpoint, a write-badged client of `ramdisk#1` | content-addressed block store (track B, `idl/blockstore.wit`, [docs/storage](docs/storage/README.md)); the shell holds a client with the get, put and publish badges in slot 25 and lends it for `REQUEST_BLOCKSTORE` (300-KRN-0001); its recovery-key calls (`blockstore.wit` 2.4) answer only a client badged `BADGE_RECOVER`, which no program holds yet (308-STO-0028); a write-badged client of a second disk in slot 4, when `init` lends one, holds the copy of chosen names (`blockstore.wit` 2.5, 309-STO-0040); the copy's names are listed and a name only the copy holds is brought back into the store, the copy read-only beside a store that does not mount (`blockstore.wit` 2.6, `blocks rebuild`, 309-STO-0041) |
| `storefs` | service endpoint, with the right to badge; the block store's client that may get, put and publish (slot 25) | the store's file face (311-STO-0032, `idl/vfs.wit` over the store's trees `fs/<volume>`): `mind::fs` asks it for every volume but `vfs_server`'s, through the shell's client in slot 42 (`SLOT_STOREFS`, badged `BADGE_USER`), which the shell may lend on; a program without one gets `NotFound` for a store volume (311-KRN-0190). Its `scope` and `adopt` make a narrower client, of one directory, read-only or writable, that ends with its task (311-STO-0037); the shell lends a program a writable one of its file's directory for `REQUEST_FILE`, and the `store` suite runs two writers, a writer cut and the scopes through `fsstep`. Started after `blockstore`, and off with it |
| `gpio` | service endpoint, the registers of the first BCM2711 GPIO and the first PL061 the firmware's tables name (issue 206), a VFS client | the pins of ARM boards (issue 207, `idl/gpio.wit`): every pin's function among input, output and the alternates, level and pull, with names and the board's header from `hwdocs/` when the disk has it; anyone may read, the control badge (the shell's, lent for `REQUEST_GPIO`) changes pins the board does not reserve; each change is logged. Not started without a controller (QEMU has none) |
| `battery` | [On frost](docs/boards/poco-c40-gauge.md) the reader holds I2C6 and read-only PM6125 0x810 (cable, Power and Volume Down). Its supervisor holds the battery client and a low-charge-only init client. On ACPI the reader holds a service endpoint, the embedded controller's two ports the ECDT names (`PLATFORM_PORTS`), the SMBus host's base and the AC adapter's bit in the controller's space from the DSDT as arguments | the battery (211-PRT-0008, `idl/battery.wit`): reads the Smart Battery System behind an ACPI embedded controller's SMBus host every 5 s (charge, minutes left or to full, the power source from the adapter's bit where `_PSR` names it, current, voltage, capacities); logs changes of the source and of the charge by 5 %; only reads. Started where the ACPI tables name an ECDT and an ACPI0001 host (the MacBook Pro), not on QEMU |
| `loader` | service endpoint, RTC/VFS/audio/TTS client endpoints, spawn privilege, a VFS client of `system/own/`, a `keystore` client for programs' secrets clients | reads application ELF files from the disk and starts them with the standard client capabilities; in a launch session (`idl/loader.wit`) also with the capabilities the launcher lends (slots 7–12); a helper (`helper`, 1.8, 109-KRN-0096: `parse` for one session) with nothing but its caller's endpoint; a Linux x86-64 program (`linux`, 2.1, 000-LNK-0064) under the runtime `linuxrt`, in its own task, with the same grants |
| `audio_gw` | service endpoint; Intel HD Audio's BAR0, its IRQ where it has one, 204 KiB DMA; or AC97's BARs, IRQ and 200 KiB DMA; or the H5's codec and DMA engine pages and 200 KiB DMA (100004-KRN-0316); `usb_host`'s client badged for audio | audio gateway: playback (PCM, tones) and microphone capture through DMA rings: Intel HD Audio (every PC; the codec's output and input paths found from its pin configuration, 551-DRV-0010) or AC97 (QEMU's legacy card). A USB Audio Class 1 device (16-bit, 48 kHz) takes the codec's place while it is plugged in (000-DRV-0073); of several, the one set up last (000-DRV-0080); one that only records leaves the output with the codec (205-DRV-0170). A Bluetooth sink (`audio.wit` 1.3, 700-DRV-0110): while `bt_hci`'s stream to headphones listed as `audio` runs, the output goes to them, the capture stays the device's |
| `tts` | service endpoint, audio gateway client | text to speech (Russian and Latin script), streamed to `audio_gw` |
| `video_gw` | service endpoint, a VFS client, a compositor client, `usb_host`'s client for cameras; on the A733 `sunxi_ve`'s | video gateway (issue 158, `idl/video.wit`): cameras and their frames for the program started for one (the shell's client, lent for `REQUEST_CAMERA`); one owner per camera and a stream for each, so two programs show two cameras at once (158-DRV-0082); the compositor's camera mark while a stream is open. Every USB video class camera through `usb_host` (`mind::uvc`: its descriptors, the probe and commit of a YUY2 or Motion JPEG frame size, frames from its isochronous or bulk payloads, Motion JPEG decoded by `mind::jpegdec`, or on the A733 by its video engine (205-DRV-0186), scaled to the size asked for); each camera's modes listed and the one a stream's camera sends named (`video.wit` 1.1, 158-DRV-0083), its MJPEG modes offered too (1.2, 158-DRV-0084); up to 3 programs follow a stream another owns (1.3, 205-DRV-0166); with `video/synthetic` on the boot disk, a moving test pattern as well, or two |
| `virtio_net` | service endpoint, the memory BAR of a VirtIO network card's modern interface and an MSI-X vector (or, for a legacy card, I/O BAR0 and its IRQ line), 160 KiB DMA | network card driver (modern VirtIO with MSI-X, or legacy): raw Ethernet frames (`idl/net.wit`); its clients are `netstack` and the shell's `net` diagnostics. One instance per card (issue 105): `virtio_net` drives the first VirtIO card in PCI order, `virtio_net#1` the second, each with its own device, DMA region, endpoint and restart budget. Completes TCP/UDP checksums of sent frames when the stack asks and the card offers it (issue 106). Frames to and from `netstack` go through a ring the stack lends it (issue 107), not one call each |
| `rtl8168`, `rtl8168#1` | service endpoint (one per instance: the first and the second 10EC:8168 in PCI order, the DEXP's two ports, 211-KRN-0187), the card's BAR2 with memory decoding only (`PLATFORM_DEVICE_BAR_IDLE`), its MSI where it has one, 2 MiB DMA, the card's PCI index as an argument | RTL8168 Ethernet driver (213-KRN-0114, [hardware status](hwdocs/rtl8168.md)): raw Ethernet frames (`idl/net.wit`) for `netstack`; it turns on bus mastering only once its rings are ready. Physical traffic is not verified yet. Absent without the card (PCI 10EC:8168) |
| `rtw89_wifi` | initially non-mastering BAR2, retained 8 MiB disjoint command/RX DMA, read-only firmware VFS client, a `wlanhw` endpoint whose client goes to `wlan` (213-KRN-0123) | the Ryzen's RTL8852BE as `wlan`'s radio (213-DRV-0032); no usable network link yet ([hardware status](hwdocs/rtl8852be.md)) |
| `rtw88_wifi` | initially non-mastering BAR2, 1 MiB DMA below 4 GiB, read-only firmware VFS client, a `wlanhw` endpoint whose client goes to `wlan` | the DEXP's RTL8821CE as `wlan`'s radio (550-DRV-0042); not yet run on the chip |
| `bt_hci` | a `usb_host` client with the Bluetooth badge, or on the Orange Pi 4 Pro the kernel's channel on UART1; a read-only firmware VFS client | the HCI driver of a USB Bluetooth controller, the DEXP's RTL8821C half (700-BLT-0001) or the Ryzen's RTL8852B half (700-BLT-0004): reset, its patch from `data/firmware/rtl_bt/`, then the host stack `bt_host` linked in for the testing stage (700-BLT-0005 to 0009): links, pairing, an A2DP source with AVRCP's absolute volume, a HID host, HID over GATT, for the devices `data/bluetooth/devices.txt` (or `data/inbox/bt-devices.txt`) lists only, nothing more than main's two commands when none is listed and no listening asked; listening rounds when `data/bt-listen.txt` asks (700-BLT-0003). The devices listed are tried at once from the start, a page beside an LE connection, none holding the others back, and a classic HID device gets a pairing window of five minutes (paged every 3 s) at the start, after its key is refused, or when the owner names it in `data/inbox/bt-pair.txt` (700-BLT-0015). A Magic Trackpad's gestures (700-BLT-0013) go by `data/input/trackpad.conf`, as the MacBook's do (700-BLT-0014). Started only when `usb_host` runs (700-KRN-0176), or on that board after `aic8800` (205-KRN-0390) |
| `bcm_wifi` | service endpoint (`idl/wlanhw.wit`; only `wlan` gets a client), the card's BAR0, 512 KiB DMA below 4 GiB, its MSI or INTx line, a `vfs_server` reader's client for its microcode in `data/firmware/b43/` | driver of the MacBook Pro's Broadcom BCM4331 Wi-Fi (550-DRV-0006, 550-DRV-0027): reads the chip and its SPROM, loads the microcode from the disk and runs the radio for `wlan`. Absent without a Broadcom network controller |
| `netstack` | service endpoint, clients of the first two wired card drivers that run among `virtio_net`, `virtio_net#1`, `rtl8168` and `rtl8168#1`, and of `wlan` while it runs (its third card); a read-only scope of `data/machine/` | network stack (smoltcp): DHCP with a static QEMU fallback, sending the machine's name (option 12), ARP, ICMP echo, a DNS resolver, UDP and TCP sockets (`idl/socket.wit`); an interface per card with its own DHCP, a flow goes out through the card whose network holds the destination, else through the first with a gateway; shell commands `ip` (every card with its frame counters; `ip offload on|off`: transmit checksum offload, off by default, see [docs/profile/network.md](docs/profile/network.md)), `ping`, `nslookup`, `fetch`; benchmark program `netbench` |
| `netpolicy` | service endpoint, network stack clients (an unbadged one to mint grants from, the policy badge), a VFS client | network policy broker: grants each program that asks for the network (`REQUEST_NETWORK`) a stack client limited to the destinations, term and volume `netpolicy.txt` names for it (an address, or a host name looked up when the grant is made at the file's `resolver`, 351-NET-0003); the policy changes while the system runs with `netpolicy add|remove <line>`, after the user agrees, and is kept in its private directory `system/netpolicy` (108, [docs/network/policy.md](docs/network/policy.md)); `netgrants`, `netrevoke <program>` in the shell; test program `netcheck` |
| `parse` | service endpoint | parser service (109-NET-0008, `idl/parse.wit`; for each `download`, a process of its own that holds only that session's endpoint, 109-NET-0010): turns bytes from outside into typed messages for the program that holds the network and the files, so that program parses nothing itself (MC-11.11, Appendix B.6's session parser): the heads of HTTP responses for `download`, and release channels and boot manifests for the updater and the shell's `release` (351-NET-0011), whose client takes an answer only if it encodes again to exactly the bytes it gave; nothing kept between requests, a refusal logged with the client's PID, restarted by `init` if it fails ([docs/network/airlock.md](docs/network/airlock.md)) |
| `tpm` | service endpoint, the TPM's registers when the kernel hands them out (`PLATFORM_TPM`) | TPM service (351-DRV-0015, `idl/tpm.wit`): drives a TPM 2.0 over the CRB or FIFO interface, seals secrets to it for the key service's badge and unseals them, and tells anyone what TPM it is (`tpm` in the shell). The kernel does not hand out the registers yet ([requests-KRN.md](issues/requests-KRN.md)), so it reports no TPM |
| `keystore` | service endpoint, an `rtc` client, a VFS client for its own directory, a `tpm` client that may seal | key service: the device key (Ed25519 made once from RDRAND, kept across boots in its private directory `system/keystore` of the boot disk, unencrypted, 351-NET-0005; sealed by the TPM where the TPM service has one, 351-NET-0006, which waits for the kernel's half; its public key logged in the OpenSSH form) and its self-signed certificate; signs only for the TLS service's badge, only TLS 1.3 client handshakes, at most 4096 times per boot, each logged (`idl/keystore.wit`); keeps each program's secrets, sealed under the device key and the program's name, for the client the loader gets for that program (1.4, 000-NET-0045); where no TPM seals the device key, seals it under the owner's passphrase once one is set (Argon2id, `system/keystore/device.locked`), then starts without it until `unlock` opens it (1.6, 308-NET-0055; no task may unlock it yet, 308-KRN-0205) |
| `wlansim` | service endpoint | a stand-in radio for QEMU, which has no Wi-Fi device (`idl/wlanhw.wit`, 550-NET-0018): one simulated WPA2 access point with a small network behind it; only the tests' images carry it |
| `wlan` | service endpoint, the running radio's client (`bcm_wifi`, `bcm_fmac` over `idl/wlanfm.wit` with the argument `fullmac`, else `wlansim`), which no other task holds, a `keystore` client for the keys of remembered networks | the 802.11 station (550-NET-0018, 550-KRN-0097): `idl/net.wit` to `netstack`, as its third card, and `idl/wifi.wit` to the shell's client, which it lends to `wifi`; a new key replaces a remembered one only after the selected access point accepts the handshake (100005-NET-0128). Started only when a radio runs |
| `tls` | service endpoint, `rtc` and VFS clients, the key service's signer client | TLS 1.3 client (rustls with a RustCrypto provider) over flows its clients lend (`idl/tls.wit`), so their network policy holds; server certificates verified against `tlsroots.pem`, or a server known by the SHA-256 of its public key (`connect-pinned`, 351-NET-0002); the device certificate on request; shell commands `https`, `tls cert`; programs get the shell's client with a flow grant (`REQUEST_TLS`, 351-APP-0017). Needs RDRAND (in QEMU: `-cpu qemu64,+rdrand`, `-cpu max` or `-cpu host`) |
| `ssh` | service endpoint, the key service's client for SSH logins (`BADGE_KEY_SSH`) | SSH client (351-NET-0027): files read over SFTP and terminals on other machines (265-NET-0111) for programs, through flows they lend (`idl/ssh.wit`); the login is signed by the key service, so the device key never leaves it; the shell holds its client in `SLOT_SSH` (351-KRN-0115) |
| `windows` | service endpoint, its own program client | window broker (`idl/window.wit`, issue 157): keeps the windows of programs (surfaces in its memory, lent to the program and to the window manager) so they outlive the manager; init gives it a 128 MiB memory quota, since a pixel window has room for the screen (issue 163); one manager at a time detaches (windows stay, hidden) or closes all; test programs `wintest`, `winmgr` |
| `sysmon` | service endpoint, observe privilege | system information (`idl/sysinfo.wit`): the kernel's `STAT` records, load samples every 100 ms (300 kept) and every second (600 kept), load averages; at most 20 requests at once and 40 per second per client; who holds what (`holders`, `authority`, the derivation links in `caps`) only to the client with the authority badge |
| `nnd` | service endpoint, read-only scopes of `data/models/` and `models:`, its quota and workers by `data/memory.conf` | the model service (`idl/nn.wit`, [docs/nn/runtime.md](docs/nn/runtime.md)): checked `nrl.model/0` packages loaded read-only and run for programs, each known by the badge the shell mints for its start (262-APP-0112, 262-KRN-0178) |
| `updater` | service endpoint; `rtc`, `tls` and `parse` clients, a VFS client badged for the update zone (the slot that did not boot and the boot records); `init`'s client badged for `reboot`; the flow grant the policy names for it; the firmware variable privilege | the self-update service (`idl/update.wit`, [docs/update/updater.md](docs/update/updater.md)): checks a release channel with the release key built into it, stages the newer release's boot files in the other slot (resumed, each checked by SHA-256 against the manifest signed with the boot key), boots it on trial through `init`'s restart and confirms it on the disk once the trial outlives the kernel's deadline; it acts by itself as `update.txt` says, and no program holds a client of it yet |
| `shell` | screen, init/loader/sysmon and other client endpoints, process control, input, the serial line (COM1 ports; the PL011 on aarch64) | the `MIND>` command shell |

Every service but `logd` also holds a client of `logd` in slot 12 (`SLOT_LOG`): its `println!` lines go to the system log as well as to its own buffer (`LOGS`). How many services run depends on the machine, since drivers start only with their devices, so the first application's PID does too; `svc` lists the services with their PIDs. The task table grows as needed (issue 171). Tasks and endpoints are charged to quotas delegated at spawn: `init` holds the root quota (65 535 tasks and 65 535 endpoints, `QUOTA_MAX`), keeps 256 of each for the services and their restarts and gives the rest to `loader`, so there is no fixed count of applications; each application gets no tasks and may create four endpoints.

The shell runs in ring 3. It reads the UART itself, forwards bytes to the focused program through the input privilege, and prints that program's console output to COM1 with a `[PID n]` prefix. Focus is a kernel mechanism set only by the holder of process control: the focused task's screen is shown and receives keyboard input; when it exits, or on Ctrl+Z (an input event flagged as attention), focus returns to the shell and the shell gets a notice. The kernel writes to COM1 only its boot line, kernel exceptions and panics.

### IPC

Endpoints are rendezvous points. `IPC_SEND` blocks until a receiver takes the message; several senders queue in arrival order, each until received or its timeout (no refusal for a long queue since ABI 3, 000-KRN-0010). `IPC_CALL` sends and then waits for the server's `IPC_REPLY`, so a client needs no reply endpoint of its own. A message carries two data words and, optionally, one capability from the sender's slot (the rights mask narrows endpoint rights only — memory is narrowed with `CAP_MINT`; transfer requires the grant right on the endpoint used; with `CAP_TRANSFER_MOVE` in the rights word the capability is moved, not copied). The receiver learns the sender's PID and the badge of the capability it used: `CAP_MINT` can label an endpoint capability with a badge once (children keep it), so one endpoint tells clients with different rights apart. If a server dies while a client waits for its reply, the client is woken with `ERR_PEER`; a send to an endpoint that no live task can receive from fails with `ERR_PEER` at once. The endpoint word may carry a timeout in milliseconds (`IPC_TIMEOUT_SHIFT`, `call_timeout`, `recv_timeout`, `send_timeout`): when it passes, the operation fails with `ERR_TIMEOUT`, a queued send is withdrawn with its capability, and a server's late reply to an abandoned call fails with `ERR_PEER`. A server can keep a client waiting: `IPC_SAVE_REPLY` moves the pending reply into a one-time capability (it cannot be transferred), the server goes on receiving other requests and later answers with `IPC_REPLY` naming that slot.

A driver can bind its interrupt line to its endpoint (`IRQ_BIND`): the interrupt then arrives as a message with the IRQ flag, so one loop serves both clients and hardware. The kernel masks the line when it fires; the driver reopens it with `IRQ_ACK` (or `IRQ_WAIT` for drivers that only wait for interrupts).

### libmind SDK

`libmind/` (crate name `mind`) is the only place with `int 0x80`. A program is:

```rust
#![no_std]
#![no_main]
mind::entry!(main);
fn main(info: &'static mind::BootInfo) {
    let screen = mind::gfx::Screen::new(info).unwrap();
    screen.text(24, 24, b"HELLO", 2, 0x00FFFFFF, None);
    mind::println!("uptime {} ms", mind::time::uptime_ms());
    while mind::input::wait_or_exit(100).is_none() {}
}
```

Add `libmind = { path = "../libmind" }` to the crate's `Cargo.toml`. Modules:

| Module | Contents |
|---|---|
| `sys` | raw syscall, `Error`/`Result`, mailbox set up by `entry!` |
| `process` | `exit`, `spawn` (through `loader`), `alive`, `log`, `print!`/`println!`; `request!` (what the program asks its launcher for: `REQUEST_CONSOLE`, `REQUEST_SYSINFO`, …); `about!` (what the program does, for `--help` and the shell's `help <name>`; `section` finds it in a program file); `spawn_image`/`loader_done` for `loader` |
| `time`, `input` | `sleep`, `uptime_ms`, `rdtsc`; `read_key`, `wait_key`, `wait_or_exit` (Esc exits) → `Key` (`code()`: character, Enter, Esc, arrows, Home/End, PgUp/PgDn, Ins/Del, F1–F12; `char()`, `text()`, `shift()`/`ctrl()`/`alt()`) |
| `tui::viewer` | file viewer core shared by `view` and the file manager: a `Source` read through a window cache, text with or without wrapping and line numbers, hex dump, search ignoring case, go to |
| `tui` | text UI on the 8×16 font: `Grid` of cells (text with clipping, frames with titles, fills, bars in 1/8 cells, braille time-series graphs), `Terminal` (the grid on the program's screen, redraws only changed cells, cursor), themes `CLASSIC` (Norton Commander colours) and `DARK`, widgets (`ListState`, `InputLine` with UTF-8 editing, `History`, `MenuBar`, `fkey_bar`, dialogs, `progress`) |
| `keys` | ring 3 key decoders: `Ps2` (scan code set 1, modifiers, Caps, Num and Scroll Lock, US and Russian layouts) and `Vt` (UART: VT100/xterm sequences, UTF-8); `Key::latin()` gives letter commands in either layout |
| `ipc` | `Endpoint::{create, send, call, recv}`, `reply`, `drop_cap`, `Message` |
| `mem` | `Pages` (private blocks, freed on drop, `share()`), `Mapping` (shared memory by capability), `dma_physical` |
| `dev` | `Ports`, `Irq`, `Mmio`, `Dma`, `Uart` (a 16550 or a PL011, by the slot's capability), `input_event`, `compositor_pull` (and `_frame`, `compositor_release`), `cap_info` — for drivers |
| `keyboard` | the keyboard service (`idl/keyboard.wit`) and key delivery over the PS/2 decoder, shared by `ps2_kbd`, `virtio_input` and `usb_hid` |
| `hid`, `usb` | USB HID reports (boot keyboards to PS/2 codes with key repeat, report descriptors of mice and tablets, and of touch screens: `Touch`'s contacts and `TouchPointer`, the first contact as an absolute pointer, 100006-DRV-0159); a trackpad's gestures and their settings (`GestureSettings`: `data/input/trackpad.conf`'s format, keys and limits; `trackpad_conf::Reader` reads it for a driver, 700-BLT-0014); a class driver's client of `usb_host` (`idl/usb.wit`: badges, the interface description, the lent buffer) |
| `uvc` | USB video class (issue 158, with `alloc`): a camera's descriptors (formats, frame sizes, intervals, the streaming interface's alternate settings), the probe and commit controls, the choice of a YUY2 or Motion JPEG frame size by the picture and rate asked for (158-DRV-0084), rate and setting, a camera's modes and the bytes a second its settings carry (158-DRV-0083), and frames assembled from isochronous or bulk payloads |
| `block` | block device client (`Device`) and the driver loop (`serve`, `Driver`) |
| `gfx` | `Screen`: pixels, rectangles, 8×8 font text, UTF-8 text in the 8×16 font (`text16`, `glyph16`) |
| `font16` | MIND Mono 16, the 8×16 text font: a subset of Terminus Font under the SIL OFL 1.1 with the Latin letters of Europe, Greek, Cyrillic, box drawing, block elements and braille ([fonts/](fonts/README.md)) |
| `stat` | kernel observation (`STAT`): records of tasks, CPUs, memory, physical map, address spaces, capabilities, endpoints, IRQs, devices, and their names |
| `rtc`, `fs`, `audio`, `tts` | clients of the RTC, VFS, audio and speech services (`fs::File`, `fs::Dir`, `fs::list`/`mkdir`/`remove`/`rename`/`metadata`/`volume`, `fs::use_endpoint` for a lent VFS client, `fs::check`, `audio::Stream`, `audio::wait_space`, `tts::say`) |
| `util` | `Decimal`, `FixedBuf` (`core::fmt::Write` into a fixed buffer) |
| `pattern` (feature `alloc`) | name masks (`*`, `?`) and simple regular expressions with case folding (`fm`, `find`, `msh`, `agent`) |
| `regex` (feature `alloc`) | regular expressions with groups, alternatives, counted and shortest repeats, words and Unicode, in time that grows with the text only; replacements with `$1` (`edit`, `grep`, 257-APP-0286) |
| `heap` | program heap: with the cargo feature `alloc` (`libmind = { path = "../libmind", features = ["alloc"] }`) a program gets a `GlobalAlloc` and can use `Vec`, `String`, `Box` after `extern crate alloc;`; `mind::heap_stats()` |

The SDK also supplies the panic handler (logs the message and exits the task) and `memset`/`memcpy`/`memmove`/`memcmp`. `common/abi.rs` remains the single ABI definition shared by the kernel, the bootloader and `libmind`.

### Text to speech

`tts` is a formant synthesizer written for MIND CORE (no recorded voice data): text → phonemes → targets for five cascade formants, a nasal pole/zero pair and a parallel noise branch, with a KLGLOTT88 glottal source at 16 kHz, then upsampled to 48 kHz stereo and streamed to `audio_gw`. Pauses and the end of a phrase are digital silence: 30 ms after the excitation stops the filters' state is cleared, so no fixed-point limit cycle keeps a quiet tone going.

* Russian: letter-to-sound rules with palatalization, final devoicing and voicing assimilation, «-тся», «-ого/-его», akanye/ikanye around the stress. Stress comes from `phonetics/data/stress_ru.txt` — about 13 700 word forms among the 30 000 most frequent ones on which the heuristic is wrong, plus forms with «ё» — and otherwise from the heuristic: words ending in a consonant are stressed on the last syllable, others on the penultimate, «ё» is always stressed. The lookup is a binary search that treats «е» and «ё» as the same letter, so text typed without «ё» («еще», «зеленый») gets it back. The forms are taken from the OpenRussian dictionary (CC BY-SA 4.0, https://github.com/Badestrand/russian-dictionary) by `python3 scripts/stress_openrussian.py <CSV directory> ru_50k.txt 30000 > forms.txt` (frequency list from hermitdave/FrequencyWords); homographs such as «дома» or «замок» are left out. `python3 scripts/stress_exceptions.py forms.txt` merges forms written with the stressed vowel in upper case (дОбрый) and keeps only those the heuristic gets wrong.
* English (Latin script): pronunciations of about 18 700 of the 20 000 most frequent English words from CMUdict (`phonetics/data/lexicon_en.txt`, BSD licence, binary search), a few hand corrections in `text.rs`, and simplified spelling rules for other words. The phoneme set adds the English vowels [ɪ ʊ ʌ ɝ] and voiced [ð]. `python3 scripts/lexicon_en.py cmudict.dict en_50k.txt 20000` rebuilds the lexicon (frequency list from hermitdave/FrequencyWords). Digits are read one by one.
* Prosody: phrase declination, a pitch rise on stressed vowels, falling or rising final intonation for `.` and `?`, pauses for punctuation and between words.

```rust
mind::tts::say("Привет. Я разум корабля.")?;          // blocks until the speech is queued
mind::tts::say_with("Hello world.", 140, 90)?;         // pitch 140 Hz, 90 % rate
```

`say [-p <pitch Hz>] [-r <rate %>] [text]` speaks the text given on the command line (`say привет мир` — the shell accepts UTF-8 from the UART), or `say.txt` from the boot disk, or a greeting. The same synthesizer modules build on the host: `rustc --edition=2021 -O tests/tts_host.rs -o /tmp/tts_host && /tmp/tts_host "текст" out.wav` writes a 16 kHz WAV, and `rustc --edition=2021 --test tests/tts_host.rs` runs the text-rule tests. Intelligibility was tuned against the offline Vosk small models: on 30 Russian test phrases about 68 % of the words are recognized (59 % without the stress dictionary), on 30 everyday English phrases about 53 % (42 % with spelling rules only); the voice is clearly synthetic.

### Program loading

`RUN <name>` and `LIST` for applications are `CALL`s from the shell to `loader`, like any program's. For `RUN`, `loader` opens `<name>.elf` (or the given path, if it contains `.` or `/`) through `mind::fs`, reads it into its own page block and calls `SPAWN` with a capability for that block and a grant list of the standard client endpoints; the kernel parses and copies the ELF into the new task and the block is freed. For `LIST` the shell passes a memory page and `loader` writes the list of `*.elf` files in the root of the disk into it. On a disk booted from a slot (`MIND/A/` or `MIND/B/`) that holds any `*.elf` other than the boot files, a name without `/` is opened, and `LIST` lists, in that slot instead, so that a release's applications run with its services (351-KRN-0151); `loader` logs at start which one it uses. Programs start other programs with `mind::process::spawn(name, grant)`, a `CALL` to `loader` that may pass an endpoint for the child's INIT slot. `RUN <service>` goes to `init` instead. Only `init` and `loader` hold the spawn privilege, only `init` may spawn boot images or services; service names and `kernel` are not loaded as applications.

### Block devices

Storage drivers are separate ring-3 services that speak one block protocol (`BLOCK_INFO`, `BLOCK_ATTACH`, `BLOCK_READ` in `common/abi.rs`): the client attaches a 64 KiB buffer once by capability, and every read of up to 128 sectors fills it. `mind::block` provides both sides — `Device` for clients and `serve`/`Driver` for drivers. The drivers poll their controllers (no interrupts yet); AHCI and xHCI registers arrive as MMIO capabilities mapped uncached, and the kernel allocates each driver a DMA region (64 KiB aligned) whose physical address only that driver can query.

* `ata`: primary channel, PIO, up to 128 sectors per command.
* `ahci`: takes the HBA from firmware (BIOS/OS handoff), uses the port whose disk the system was started from, else the first with a SATA signature, IDENTIFY and READ DMA EXT through one command slot.
* `usb_host` and `usb_storage` (issue 164): `usb_host` takes the xHCI controller from firmware, resets it, enables USB 3 ports or resets USB 2 ports, addresses every device (behind hubs too) and configures the endpoints of the interfaces it has class drivers for; `usb_storage` claims the mass storage interface (class 08/06/50) of the disk the system was started from, else the first with a medium, through it and reads with SCSI READ(10). Other USB devices (a keyboard) go to their own class driver (`usb_hid`).
* `virtio_blk` (issue 202): a VirtIO disk, the boot disk on aarch64 `virt`; up to three instances, one per disk.
* `nvme` (issue 205): the first namespace of the first NVMe controller, an admin and one I/O queue pair, commands polled; the boot disk in the CI groups "x86: NVMe boot disk" and "aarch64: NVMe boot disk".

### Virtual file system

`vfs_server` opens the block drivers it was given (the first three that run, in the order ATA, AHCI, USB, VirtIO, NVMe) and mounts as the boot disk the FAT12/16/32 volume, with or without an MBR, that the bootloader was loaded from and that holds the manifest it verified (211-KRN-0012); the RAM disk (`ramdisk`, 8 MiB) is formatted as FAT16 (`MIND RAM`) when blank and mounted as `ram:`. Its contents never outlive the boot. The FAT code (`vfs_server/src/fat.rs`) reads and writes FAT12/16/32: long names in UTF-16 (Cyrillic included) with unique `~N` aliases and checksums, cluster allocation on every FAT copy, directories that grow, the fixed root of FAT12/16, `.` and `..`, moves between directories (not into themselves), times from the RTC, the dirty bit in FAT[1] from the first change until a flush, and an unknown free count in FAT32's FSInfo. Sectors go through a 64-sector cache with read-ahead and write-back; a flush writes the changed sectors in LBA order and empties the drive's cache.

The protocol is `idl/vfs.wit` (MIND IDL): handles of volume roots, directories and files; `open-dir`, `open` (write, create, truncate, new), `read`, `write`, `truncate`, `stat`, `list`, `remove`, `rename`, `volume`, `flush`, `close`, and `check` (2.1: a read-only consistency check of the volume). Every path is relative to a directory handle and `..` is refused. A handle belongs to the client that opened it (PID and badge) and is never wider than the one it was opened from (MC-3.4). The badge of a client's capability decides what it may change: applications (through `loader`) read only; the shell's client carries `VFS_BADGE_USER` and writes on `ram:` outside the reserved `ram:system/` tree (205-KRN-0353) and in `data/` of the boot disk — boot files and the rest of the disk stay read-only. A removed file's handles are closed. Clients use `mind::fs`:

```rust
let mut file = mind::fs::File::open("EFI/BOOT/BOOTX64.EFI")?;
let mut chunk = [0u8; 4096];
let n = file.read(&mut chunk)?;
mind::fs::list("ram:", |entry| mind::println!("{} {}", entry.name_str(), entry.size))?;
let mut notes = mind::fs::File::create("ram:notes.txt")?; // needs a writing client (the shell's)
notes.write(b"hello")?;
notes.flush()?;
```

The block drivers read and write (ATA WRITE SECTORS, AHCI WRITE DMA EXT, USB SCSI WRITE(10), write protection from MODE SENSE(6)) and flush the device's write cache: FLUSH CACHE EXT for ATA and AHCI, or FLUSH CACHE without 48-bit addressing; SYNCHRONIZE CACHE(10) for USB; FLUSH for NVMe; `VIRTIO_BLK_T_FLUSH` for VirtIO. A device that says it has no write cache, or has it off (IDENTIFY words 82 and 85; NVMe's VWC and its Volatile Write Cache feature; no `VIRTIO_BLK_F_FLUSH`), has its flush answered done with no command. A USB disk's cache is not asked, since a JMicron bridge lost the next command after the caching page's ask, so its flush is always sent, and one that refuses or does not answer a flush has it answered failed, never done; each driver says once in its log which it was (307-DRV-0055). `write` and `flush` (`idl/block.wit` 1.1; the data travel as sealed read-only memory, so nobody can change them while the driver writes) are served only to a client whose endpoint capability carries the write badge, which `init` gives to `vfs_server` alone (Appendix B.6). An endpoint capability can carry a 16-bit **badge**, set once by `CAP_MINT` (`mind::ipc::mint_badged`); the server sees it with every message sent through that capability (`Received::badge`), so one endpoint serves clients with different rights. 

Each request is a MIND IDL buffer call: the path and the file data (up to 16 KiB per `read` or `write`) travel in a buffer the client lends for one call and revokes before reading the reply. A listing gives each entry's size, attributes (`VFS_ENTRY_*`: directory, hidden, system, read-only, archive) and FAT modification time (`mind::fs::fat_time`), in pages of 16 entries. Handles of dead clients are recycled. A power loss before a flush can lose the changes since the last one; a power loss during one leaves what FAT allows (no journal): see [docs/profile/threat-model.md](docs/profile/threat-model.md). `RUN files` lists the boot disk and reads two files. The x86 launchers' `fat:` drive is an IDE disk (aarch64: a VirtIO disk); the USB image is read through `usb_storage`; an NVMe boot disk through `nvme` (`qemu_smoke.py --disk nvme`, on both architectures).

### Audio gateway

`audio_gw` drives an Intel HD Audio controller (every PC; the codec's output and input paths found from its pin configuration, 551-DRV-0010) or, without one, an AC97 controller (QEMU's legacy card), found on PCI by the kernel. On either: a ring of 32 DMA buffers of 4 KiB (48 kHz, 16-bit stereo), buffer-completion interrupts delivered as IPC messages, and client PCM copied from a buffer the client lends for one call (read-only). `mind::audio` offers `info`, `tone(hz, ms)`, `play`/`play_all` (interleaved `i16`) and `stop`. `RUN beep` plays the opening of "Also sprach Zarathustra" as client PCM: C, G and C, E falling to E flat, then the timpani's C and G (551-APP-0149). The microphone side is a second ring of 16 capture buffers (the card's PCM in, 48 kHz stereo): `AUDIO_RECORD_START/READ/STOP`, `mind::audio::record_start`, `record_read`, `record_stop`. `listen [seconds]` (1–10, default 3) records with a level meter on its screen, reports frames, peak and RMS, and plays the recording back. `mind::voice` (feature `alloc`) is the voice front end ([docs/voice](docs/voice/README.md), V0): a `Source` (`Microphone`, or `Wav` — a 16-bit PCM file at any rate) becomes a 16 kHz mono `Stream` (polyphase low-pass, nothing above 8 kHz folds back), and `Detector` cuts it into utterances (frame energy against an adaptive noise floor plus zero crossings, 200 ms hangover, 0.2–8 s). `listen --vad [seconds]` prints each utterance the microphone hears (start, length, level in dBFS), `listen --vad --wav FILE` does it for a file, `listen --wav FILE` converts a file to 16 kHz mono and plays it back. QEMU's `wav` audiodev has no capture; with `-audiodev none` the microphone delivers silence at the real rate (the `listen` test suite uses it), with `pa`/`alsa`/`dsound`/`coreaudio` it records the host microphone. When the ring is full, `AUDIO_WAIT` parks the client with a saved reply capability and the gateway answers it from the interrupt that frees buffers, so producers wait for space instead of polling; while a client waits the gateway also looks at the ring every 20 ms, because an interrupt line shared with another device (the launchers' network card) may not reach it (issue 159). `mind::audio::Stream` collects samples in its buffer and lends it in 16 KiB blocks. Add the device to QEMU with, for example, `-audiodev wav,id=snd0,path=out.wav -device AC97,audiodev=snd0`, or Intel HD Audio with `-device intel-hda -device hda-duplex,audiodev=snd0` (or a `pa`/`dsound`/`coreaudio` audiodev). Without either card the gateway reports no device (`beep` prints `DEVICE=false`).

---

### How to Build and Run

**Prerequisites:**
You will need [rustup](https://rustup.rs) and a virtual machine capable of UEFI execution. The nightly toolchain and its targets are pinned in `rust-toolchain.toml`; rustup installs them on the first build (or run `./01_prepare_env.sh`). Dependencies are pinned by the committed `Cargo.lock` files.

```bash
rustup toolchain install   # reads rust-toolchain.toml
```

CI (`.github/workflows/ci.yml`) builds with the same toolchain on Ubuntu 24.04 and runs the host tests and all QEMU suites. The same groups run on a local machine: `scripts/ci_local.sh` (the working tree; `--main`, `--ref BRANCH` merged with main, `--all` branches, each in a temporary worktree; a PASS/FAIL table), and `scripts/ci_watch.sh` fetches origin every 10 minutes and runs it on each new commit of main and of the other branches (history in `~/.cache/mind-ci-watch/history.log`). Contributors who work through coding agents, and the agents themselves, follow [AGENTS.md](AGENTS.md): tracks ([registry](TRACKS.md)), task numbers, branches, the gate to `main` and a brief to paste into a session.

*Note: Ensure QEMU and the OVMF firmware (UEFI for QEMU) are installed on your host system.*

**Build & Execution:**
The compilation and packaging pipeline is automated via bash scripts.

1. Ensure your build script is executable:
```bash
chmod +x 02_build.sh

```


2. Build the kernel, all programs and services, and the UEFI bootloader. The script places the ELF files in `usb_root/` and the bootloader in `usb_root/EFI/BOOT/` (for aarch64: `ARCH=aarch64 ./02_build.sh` builds `aarch64_root/`, see [aarch64](#aarch64-qemu-virt-issues-201204) below):
```bash
./02_build.sh

```
The programs in the image carry no symbols, which nothing in the system reads; the files under each crate's `target/` keep them, for finding the address of a fault. The crates build in parallel, as many at once as there are processors (`MIND_BUILD_JOBS=2 ./02_build.sh` sets how many). Each
writes its own log, `code_handoff/build/<crate>.log` (aarch64: `code_handoff/build-aarch64/`). The script prints a
line as each one ends, and for each one that failed, its errors and the path of its log; `code_handoff/build.log`
keeps that summary.


3. Launch the environment in QEMU, pointing it to your UEFI firmware and the generated root directory:
```bash
qemu-system-x86_64 \
  -bios /usr/share/ovmf/OVMF.fd \
  -drive format=raw,file=fat:rw:usb_root \
  -m 512 -smp 4,sockets=1,cores=4,threads=1 \
  -serial stdio -rtc base=localtime \
  -cpu qemu64,+rdrand \
  -audiodev pa,id=snd0 -device AC97,audiodev=snd0 \
  -nic user,model=virtio-net-pci \
  -device virtio-tablet-pci

```



*(Adjust the path to `OVMF.fd` depending on your OS and package manager).*

What the last four lines add:
- **`-audiodev … -device AC97`:** the sound card. `audio_gw` drives this AC97 controller, or an Intel HD Audio controller (`-device intel-hda -device hda-duplex,audiodev=snd0` in its place); without either, `beep`, `say` and `listen` find no device and stay silent. The `-audiodev` driver is the host's sound system: `pa` (PulseAudio, also PipeWire's), `pipewire`, `alsa`, `sdl`, `dsound` on Windows, `coreaudio` on macOS. `wav,path=out.wav` writes the sound to a file instead of playing it.
- **`-cpu qemu64,+rdrand`:** a processor with RDRAND. The TLS and key services refuse to work without it.
- **`-nic user,model=virtio-net-pci`:** a VirtIO network card on QEMU's user networking.
- **`-device virtio-tablet-pci`:** a VirtIO tablet. It tells the system where the host's pointer is (`virtio_input`, issue 161), so the system's pointer follows it exactly and reaches every edge of the screen; QEMU does not have to capture the pointer. Without it the PS/2 mouse reports only movement: the two pointers drift apart, and the host's leaves the window before the system's reaches the edge.

On Linux, `./03_run_qemu.sh` does the same with the VM settings of the other launchers: it uses `OVMF.fd` next to the script or, without it, the distribution's split `OVMF_CODE`/`OVMF_VARS` firmware as pflash (with a private copy of the variables); extra arguments go to QEMU (for example `-display none`). It adds the sound card, the network card, a VirtIO tablet and RDRAND as above:
- **Sound:** the backend is the first of PipeWire, PulseAudio, ALSA (with `/dev/snd`) and SDL (in a desktop session) that starts on this host. Without any, it starts without sound and says so. `MIND_AUDIO=<driver>` picks the backend, `MIND_AUDIO=none` leaves the card out. The card is an AC97; `MIND_AUDIO_HW=hda` makes it Intel HD Audio.
- **Network:** `MIND_NET=none` leaves the network card out.
- **Pointer:** a VirtIO tablet (`virtio-tablet-pci`), an absolute device: QEMU does not grab the pointer, which moves freely in and out of the window. `MIND_POINTER=ps2` leaves only the PS/2 mouse, which QEMU grabs on a click (Ctrl+Alt+G releases it); under Wayland, WSLg or Windows that grab may not hold the pointer in the window.
- **CPU:** `MIND_CPU=<model>` replaces the CPU model.
- **RAM:** `MIND_MEMORY=<size>` sets it (QEMU `-m`, default `512M`; for example `MIND_MEMORY=6G`). The system uses all of it, above 4 GiB too (issue 171).
- **Speech models:** `MIND_MODELS_DISK=<image>` attaches a model disk made by `scripts/models.py disk` as a read-only VirtIO disk; the system shows it as `models:` (issue 251, x86 for now).

On Windows, use `03_run_qemu_windows.bat` or `03_run_qemu_windows_msys2.bat`; both enable the UART console with `-serial stdio`, initialize the RTC with the host's local time using `-rtc base=localtime`, and add the AC97 sound card (through DirectSound; `set MIND_AUDIO_HW=hda` makes it Intel HD Audio), the VirtIO network card, the VirtIO tablet and RDRAND. `set MIND_MEMORY=6G` before them gives the machine more RAM (default `512M`).

From WSL with Windows interop enabled, build and launch Windows QEMU directly:

```bash
./02_build.sh && ./03_run_qemu_wsl.sh
```

`03_run_qemu_wsl.sh` uses the same VM settings as the Windows launchers. It looks
for QEMU in MSYS2 UCRT64, then MinGW64, then `C:\Program Files\qemu`, then `PATH`.
It locates `OVMF.fd` and `usb_root/` beside the script and converts their paths
with `wslpath`, so it can be invoked from any directory. To use another Windows
installation, set `QEMU=/mnt/d/path/to/qemu-system-x86_64.exe`. Any script
arguments are passed through to QEMU. Sound goes through Windows (DirectSound);
`MIND_AUDIO`, `MIND_AUDIO_HW`, `MIND_NET`, `MIND_POINTER`, `MIND_CPU` and `MIND_MEMORY` work as with `03_run_qemu.sh`.

### aarch64 (QEMU `virt`, issues 201–204)

The same kernel (with its aarch64 architecture layer), bootloader, services and programs build for aarch64 and run on QEMU's `virt` machine with VirtIO devices: the boot disk on `virtio-blk`, the network card, keyboard and tablet, the screen on `ramfb`, the shell on the PL011 in the terminal, the clock from the PL031. Four CPUs by default (`MIND_CPUS`), started through PSCI; `reboot --off` turns the machine off (issue 203). Needs the Rust targets of `rust-toolchain.toml`, `qemu-system-aarch64` and AAVMF (Debian/Ubuntu: `qemu-system-arm qemu-efi-aarch64 ipxe-qemu`):

```bash
ARCH=aarch64 ./02_build.sh && ./03_run_qemu_aarch64.sh   # aarch64_root/ (scripts/build_aarch64.sh); Ctrl+A X leaves
python3 tests/aarch64_smoke.py   # after ARCH=aarch64 ./02_build.sh --fixtures
python3 tests/qemu_smoke.py --arch aarch64   # the normal, shell, vfs, net, tls, busy and smp suites on virt (after --fixtures)
```

On Windows, `03_run_qemu_aarch64_windows.bat` runs the same machine with the Windows QEMU (the installer's or MSYS2's) and the `edk2-aarch64-code.fd` firmware it ships; build in WSL or Linux first. `03_run_qemu_aarch64_windows.bat image` boots the USB image below. The firmware search covers AAVMF (Debian, Ubuntu), edk2 (Fedora) and QEMU's own; `MIND_AAVMF_CODE` and `MIND_AAVMF_VARS` choose another.

On a Mac with Apple Silicon, `03_run_qemu_aarch64.sh` uses Homebrew's QEMU (`brew install qemu`) and its firmware, and runs the guest with the hypervisor (`-accel hvf -cpu host`) on the Mac's own cores; this is a virtual machine, not a native boot (Apple Silicon has no UEFI; running natively is issue [210](issues/210-apple-silicon-native.md), track `APL`). `MIND_MEMORY` sets the RAM (default `512M`; above `3G` the machine places RAM and PCI above 4 GiB, `highmem=on`). The macOS path is not tested here: CI and the local runs are on Linux. On macOS the build needs Homebrew's Bash and GNU sed; the steps, and what is known not to work there yet, are in [docs/apple-silicon.md](docs/apple-silicon.md) ([Russian](docs/apple-silicon_RU.md)).

The platform profile `aarch64/QEMU-virt-0` (what differs from x86-64, its TCB, threat model and evidence) is in [docs/profile/aarch64/](docs/profile/aarch64/README.md); CI runs the `aarch64` jobs next to the x86 ones.

#### A USB image for aarch64

```bash
./04_make_usb_image_aarch64.sh             # builds with ARCH=aarch64, then dist/mind-core-usb-aarch64.img
./03_run_qemu_aarch64.sh --image           # boots that image in QEMU as a USB stick on xHCI, before writing it
./05_write_usb_linux.sh --image dist/mind-core-usb-aarch64.img --device /dev/sdX   # Windows: -Image
```

- **The image.** The same MBR, FAT16 and verification as the x86 image (below), with `EFI/BOOT/BOOTAA64.EFI`, the aarch64 kernel and what `aarch64_root/` holds. There is no `ps2_kbd` or `ata` on aarch64, and `audio_gw` starts there on the H5's codec alone (100004-KRN-0316). The options are those of `04_make_usb_image.sh` (`--no-build`, `--force`, `--output`).
- **In QEMU** the system loads its programs from the stick through `usb_host` and `usb_storage`. `tests/usb_image_smoke.py --arch aarch64` checks it, in CI too. `--image` uses a snapshot: QEMU writes nothing to the file.
- **On hardware** it needs a board with UEFI firmware that boots from USB, with Secure Boot off. Only QEMU `virt` is tested. Boards (Raspberry Pi 4/5 with EDK2, servers with ACPI) are issue [205](issues/205-aarch64-boards.md).

### Bootable USB image

Run from Linux, WSL or MSYS2 with the project's Rust toolchain, Bash, Python 3
and `qemu-img` installed (the latter comes with QEMU):

```bash
./04_make_usb_image.sh
```

This rebuilds all components and creates **`dist/mind-core-usb.img`**, a complete
raw disk image of 568 MiB. The image contains an MBR with a UEFI
system partition, a FAT16 filesystem labelled `MIND CORE`, and a 64 MiB FAT16
log partition labelled `MIND LOG` that any computer mounts: MIND Core keeps each
boot's system log there (`log:`, [docs/write-disk.md](docs/write-disk.md)). The boot volume holds `EFI/BOOT/BOOTX64.EFI`,
`kernel.elf`, the services in `BOOT_FILES` of `common/abi.rs` and every other `*.elf`
built into `usb_root/` (the applications), including long names such as `compositor.elf`.

The script uses QEMU's virtual FAT image conversion, then independently checks
the partition/filesystem and compares every packaged file with the build output.
Only these files are packaged; temporary test disks in `usb_root/`
are excluded. It prints the image's SHA-256. Root/administrator access is not
needed, and the script does not write to physical disks.

Write the **entire `.img` to the USB device in RAW/DD mode** with your chosen
image-writing tool; copying the `.img` as a file onto the drive will not make it
bootable. Writing the image replaces the drive's partition table and data.
Use a drive of at least 1 GiB and select **UEFI x64** in the boot menu. A default
build's loader is unsigned: disable **Secure Boot** for it. A loader signed with
`MIND_SECURE_BOOT_KEYS` runs with Secure Boot on where the firmware has the
project's keys enrolled ([docs/update/secure-boot.md](docs/update/secure-boot.md);
tested in QEMU, not yet on a real machine). Legacy BIOS boot is not supported.
FAT16 is supported for UEFI removable media; the fallback loader path is
`EFI/BOOT/BOOTX64.EFI` ([UEFI media specification](https://uefi.org/specs/UEFI/2.11/13_Protocols_Media_Access.html)).

Options:

```bash
./04_make_usb_image.sh --force                 # rebuild and replace an existing image
./04_make_usb_image.sh --no-build --force      # package the existing usb_root/
./04_make_usb_image.sh --output /tmp/mind.img  # choose another output file
./04_make_usb_image.sh --qemu-img /path/to/qemu-img
./04_make_usb_image.sh --hwdocs                # also the hardware tables of hwdocs/ (pin names for gpio), not part of the system
```

`QEMU_IMG` can also specify the executable. Under WSL, the script automatically
checks the standard MSYS2 UCRT64/MinGW64 and Windows QEMU installation paths and
converts paths for Windows QEMU. A failed build/conversion/verification leaves
the previous output image intact. Use `--force` to explicitly replace it.

#### Write the image from Linux or Windows

Step by step, with the firmware settings for a PC and what to check after boot:
[docs/write-disk.md](docs/write-disk.md) ([Russian](docs/write-disk_RU.md)).

Two writers use `dist/mind-core-usb.img` by default. They require an explicit
**whole disk**, display its identity, size and partitions, and ask before
writing. **All existing data on the selected disk will be lost.** The Linux
writer asks for the disk's serial number (or model) typed back, then for
`ERASE /dev/sdX`; the Windows writer for its `ERASE ...` confirmation. They
refuse system disks, read-only or undersized devices, non-512-byte logical
sectors, and a disk containing the image or writer itself. The Linux writer
takes an internal SATA or NVMe disk only with `--internal` (211-PRT-0001); the
Windows writer takes USB disks only. Neither writer builds the image; run
`04_make_usb_image.sh` first if it is missing.

Linux (Python 3 and util-linux; normally already installed):

```bash
./05_write_usb_linux.sh --list                        # --list --internal: SATA/NVMe disks too
./05_write_usb_linux.sh --device /dev/sdX --check
./05_write_usb_linux.sh --device /dev/sdX              # runs itself with sudo, then asks twice
# Optional: --image /path/to/mind-core-usb.img; --internal for a SATA or NVMe disk inside this machine
```

Replace `/dev/sdX` with the drive from `--list`, for example `/dev/sdb`, **not**
`/dev/sdb1`. `/dev/disk/by-id/...` disk paths also work. `--check` only validates
the selection and image; it does not unmount or write anything. The write mode
unmounts that disk's filesystems and acquires exclusive block-device access;
active swap/LVM/RAID/crypt devices are refused. Close files/programs using the
flash drive before writing. Normal WSL disks are virtual disks, not USB drives:
use the Windows writer for a USB drive attached to Windows.

Windows 10/11, Windows PowerShell 5.1 or PowerShell 7 (no QEMU/Python needed
for writing). Open **PowerShell as Administrator** for the final write:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\05_write_usb_windows.ps1 -List
powershell -NoProfile -ExecutionPolicy Bypass -File .\05_write_usb_windows.ps1 -DiskNumber 2 -Check
powershell -NoProfile -ExecutionPolicy Bypass -File .\05_write_usb_windows.ps1 -DiskNumber 2
# Optional: -Image "C:\path\mind-core-usb.img"
```

Replace `2` with the **disk number from `-List`**, not a drive letter. The
execution-policy override applies only to that PowerShell process. `-Check`
does not lock, dismount or write. The writer uses Windows volume locks and raw
disk I/O; it stops if a volume is busy and releases its locks on error. Close
Explorer windows and applications using the drive. Keep the image and scripts
on another local Windows disk (not on the target USB disk or a network share).

Both writers flush the image to disk, clear stale backup GPT metadata beyond
the image and verify SHA-256 by reading back the written image-sized prefix.
The rest of a larger drive is not expanded into the FAT partition. After a
successful verification, safely remove/reconnect the USB drive. A cancelled or
failed write may leave an incomplete image; rerun the writer before using it.
These scripts are image writers, not secure data-erasure tools.

Non-destructive writer checks (temporary regular files only):

```bash
python3 tests/test_usb_writer.py
```

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\tests\usb_writer_windows.ps1
```

The Windows boot switch's logic against a modelled firmware and disks (`scripts/boot_switch.ps1`, [docs/write-disk.md](docs/write-disk.md) section 11):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\tests\boot_switch_ps1_test.ps1
```

To test the actual image as a USB storage device in QEMU/OVMF:

```bash
python3 tests/usb_image_smoke.py --qemu qemu-system-x86_64 --firmware OVMF.fd
# WSL with the project's Windows QEMU installation:
python3 tests/usb_image_smoke.py --qemu /mnt/c/msys64/ucrt64/bin/qemu-system-x86_64.exe
```

The test checks image contents, UEFI USB boot, the applications, CPU startup,
foreground switching and memory reclamation. Real-machine support still has
the limits documented below and in [docs/write-disk.md](docs/write-disk.md);
keyboards work through PS/2, the UART and USB HID on the first xHCI controller
(issue 164). The test
also lists and reads the image through `usb_storage` and `vfs_server`.

### Console

At the `MIND>` prompt, enter a command and press Enter (commands are case-insensitive). The console uses the 8×16 font (lower case, Cyrillic, box drawing) and keeps 400 lines of scrollback (**Shift+PgUp/PgDn**). The line can be edited: **←/→**, **Home/End**, **Delete**, **Backspace**, **Ctrl+←/→** by word, **Esc** clears it, **↑/↓** walk the history of the last 32 commands, **Tab** completes a command or a program name (several matches are listed), **Ctrl+L** clears the screen. Edits are mirrored to the UART with VT100 sequences.

* `LIST [-L] [MASK]` — the programs (`*.elf`) on the boot disk, read by `loader`, sorted down columns that fit the screen, and the boot services; `-L` — one line per program with its size and what it does; a mask (`*` any run, `?` one character, case-insensitive, several separated by spaces or commas) keeps the names that match: `LIST A*` the programs and services starting with a, `LIST -L *MON*`. `HELP` lists the shell's own commands, and Tab completes both.
* `RUN <name>` — load `<name>.elf` (or a path such as `extra/demo.elf`) from the disk and start it in the foreground; any ELF built for MIND CORE can be copied to the disk and run. `RUN app` starts the rotating-square application; `BOOT` remains an alias for it.
* `RUN app2` — launch the second application (`app2.elf`): a bouncing square, frame counter, and TSC value on screen. It prints a greeting and a status line every 30 frames to the host's QEMU console via UART.
* `clock` (or `RUN clock`) — display a large digital clock (`clock.elf`) in 24-hour `HH:MM:SS` format, with time changes also printed to the UART console. `RUN clock --text` (in `wm` and `fm`: `clock --text`) draws the time in large digits of text characters (`mind::tui::digits`) with the weekday and the date, sized to the screen or to a `wm` text window as it is resized. `clock --line` (issue u016) is a console program instead: the time and the date on one line, written again with `\r` every second in the shell, in `console` and on the serial line; Esc stops it. `dzen-clock --line` does the same with the colors of its five discs as letters.
* `RUN files` — list the boot disk and read files through `vfs_server`.
* `beep [hz]` / `beep hz ms [hz ms …]` — tones through `audio_gw`, with no screen (a console program, issue u005): one frequency sounds 500 ms, pairs of frequency and duration play one after the other, 0 Hz is a pause (`beep 440 200 0 100 880 300`); it ends when the sound has played. Without arguments, the opening of Richard Strauss's "Also sprach Zarathustra", 2.7 s, as beep's own samples (551-APP-0149). `left` or `right` first plays the notes on that channel alone, the other silent (`beep left 440 200`; the word alone sounds 440 Hz for 500 ms; 551-APP-0138).
* `play [FILE|DIRECTORY|PLAYLIST|@NAME ...]` — WAV, FLAC, MP3, Ogg Vorbis, Ogg Opus and Apple Lossless files on a screen of its own or in a `wm` window, by keys, the mouse or a finger (268-APP-0255 to 0269), with the cover in its tags, one after another with no gap, evened out by their ReplayGain or R128 tags when asked; alone it goes on with the last list where it stopped; Enter on such a file in `fm` starts it.
* `say [-p <Hz>] [-r <%>] [text]` — speak the text (or `say.txt`, or a greeting) through `tts`; its screen shows the text whole, Cyrillic too, in rows cut at spaces (issue u010).
* `listen [TIME] [--until-key]` — record from the microphone for TIME (`12`, `90s`, `5m`, up to a day), until a key, or whichever comes first, show the level, report peak/RMS and play back what it kept (up to 10 minutes; until a key, the last minute); `listen --vad [TIME] [--until-key]` — detect speech in the microphone; `listen --live [TIME] [--until-key]` — the microphone straight to the output; `listen [--vad] --wav FILE` — the same for a WAV file.
* `rec [TIME] [--mono|--stereo] [--format wav|flac|opus] [--split TIME]` — a voice recorder (269-APP-0270): the microphone into WAV, FLAC (269-APP-0272) or Opus files (269-APP-0273: speech at about 23 kbit/s) in `data/recordings/`, on the disk every second, on a screen of its own or in a `wm` window; R records, Space pauses, M marks a place, S stops; with TIME (`30`, `90s`, `5m`, `2h`) it records at once and ends; a recording whose stop never came is completed at the next start; the list plays the recordings at 0.5 to 2 times the speed with their pitch kept, renames them and keeps the deleted ones for 30 days (269-APP-0271) ([docs/tools](docs/tools/README.md), section 4.19).
* `read [FILE]` — a reader of plain texts, of FB2 and EPUB books and of DOCX and DOC documents (266-APP-0274, 266-APP-0275, 266-APP-0276, 266-APP-0278, 266-APP-0279, 266-APP-0280): UTF-8, UTF-16, Windows-1251, KOI8-R or CP866, found from the text, a page at a time on a screen of its own or in a `wm` window; lines the file broke at a column are joined into paragraphs, and Russian and English words are broken at a line's end; a book (`.fb2`, `.fb2.zip`, `.epub` without protection) has its cover, titles, tones, verse, notes, pictures and contents, and so has a `.docx` or a `.doc` of Word 97 to 2003, with its lists numbered and its tables; / finds words, M marks a page, G goes to a percentage, C shows the contents, O opens a note or a picture; each text opens where it was left; alone it lists the texts read; a worker that has nothing but the text's bytes and the window's dots reads and draws it (266-APP-0337); Enter on a text or a book in `fm` starts it.
* `gallery [DIRECTORY|FILE]` — the pictures and videos on the disk (267-APP-0281, 267-APP-0283, 267-APP-0336): JPEG, PNG, GIF, WebP, BMP and Motion JPEG in AVI as a grid of thumbnails, the newest first under their days, and each alone, fitted, zoomed, moved, turned or in a slide show, on a screen of its own or in a `wm` window; a video plays with its sound, paused, stepped and moved in by keys and presses; alone it shows `data/photos`, `data/videos` and `data/media`; N renames a file, D puts it into a trash for 30 days; Enter on a picture or a video in `fm` starts it. A worker that has one file's bytes alone decodes them (MC-11.11) ([docs/tools](docs/tools/README.md), section 4.21).
* `calc` — a spreadsheet (259-APP-0288, 259-APP-0289, 259-APP-0291, 259-APP-0292, 259-APP-0293, 259-APP-0294, 259-APP-0296, 259-APP-0297, 259-APP-0298, 259-APP-0299, 259-APP-0300, 259-APP-0301, 259-APP-0335, 000-APP-0390): sheets of 16 384 columns and 1 048 576 rows with numbers, dates, texts and formulas with 138 functions, on a screen of its own or in a `wm` window; cells pointed at in a formula by the arrows or the mouse, copies whose references go along, fills and series, formats, bold letters and colours, also by conditions, names, rows sorted and filtered, charts in windows of their own or as lines of text in the console, 1000 changes undone and done again. It keeps its books as `.ods`, which LibreOffice opens, reads and writes Excel's `.xlsx` and CSV, and says what of a file it does not show. A worker that has the file's bytes alone reads them (MC-11.11). A script asks it for values and has files converted without a screen ([docs/tools](docs/tools/README.md), section 4.22).
* `write [FILE | DIRECTORY/]` — an editor of documents (258-APP-0338, 258-APP-0339, 258-APP-0340, 258-APP-0341, 258-APP-0342, 258-APP-0343, 258-APP-0344, 258-APP-0345, 258-APP-0346, 258-APP-0347, 258-APP-0348, 258-APP-0349, 258-APP-0350, 258-APP-0351, 258-APP-0352, 258-APP-0353): a title, headings, bold, italic and coloured words, lists, quotes, code, tables with joined cells, links, pictures, footnotes, edited as they are shown: on A4 pages in their fonts, as they are printed, or as text, on a screen of its own or in a `wm` window; the file is a Word text, `.docx`, an OpenDocument text, `.odt`, or Markdown; what was not changed in it stays byte for byte, what `write` does not edit is kept, and what a file has no place for is told before it is saved; a worker that has the file's bytes alone reads it (MC-11.11); undo, search and replacement, Russian and English words that no dictionary has marked and gone through, comments with answers beside the text and changes that others recorded, accepted or taken back, and one's own recorded, in all three kinds of files, copies with their looks, a list of the headings, a copy as a web page or as PDF with its fonts in it; web pages opened as documents, the page itself left as it is; what was not saved comes back after a crash. `write FILE TEXT` is the shell's command below.
* `dictate [--model FILE] file.wav` — dictation (250): the text of a WAV, recognized offline by a Zipformer transducer in a network file (`scripts/voice_dictate/convert.py`; by default `models:asr-ru-vosk-0.54/dictate.bin`, used only if its SHA-256 is the one the model disk's `MANIFEST.json` lists). It prints the time each step took and whether AVX2 was used. `dictate --features file.wav` prints the 80 log-mel bands of every 10 ms, as Kaldi computes them. Built for `targets/x86_64-mind-float.json` (SSE2, x86 only until programs may use FP/SIMD on aarch64).
* `speak [--speaker N] [--wav FILE] (text... | --file FILE)` — Russian text said by a neural voice (252): Vosk TTS 0.7 from the model disk (`models:tts-ru-vosk-0.7/voice.bin` and `russian.dic`, each used only if its SHA-256 is the one `MANIFEST.json` lists), a sentence at a time, played through the audio gateway or written to a WAV; `--ids` prints the phoneme ids only. Built like `dictate`.
* `hear [seconds]`, `hear --wav FILE` — offline voice command recognition ([docs/voice](docs/voice/README.md), V1): waits for one utterance from the microphone (default 8 s) or takes every utterance of a WAV file, and prints `HEARD "открой файлы" INTENT=open TOOL=fm CONFIDENCE=0.95` or `NOT UNDERSTOOD`. The commands are `voice/commands.txt` (intents, phrases in Russian and English, slots), spelled with the synthesizer's letter-to-sound rules (the `phonetics` crate both use); the acoustic model `voice/model.bin` (260 KB, int8) is trained by `scripts/voice_train.rs` on our synthesizer's speech only, so it is a starting point for real voices rather than a finished recognizer. `hear` holds the audio and read-only file clients and acts on nothing. The microphone has one owner at a time (`idl/audio.wit` 1.1): while `listen`, `hear` or `voice` records, the others get `THE MICROPHONE IS BUSY`.
* `RUN pong` — IPC demo: starts `ping`, which sends a string through a shared page with `CALL` every 1.5 s; `pong` reads it and replies, and its screen keeps the last string, its sender and the number of calls answered (Esc exits).
* `view <file>` — text and hex viewer: UTF-8 text (Cyrillic), ↑/↓/PgUp/PgDn/Space/Home/End, F2 wrap on/off (←/→ shift long lines), F4 hex/text, F5 go to a line, `0x` offset or `N%`, F7 search ignoring case (Shift+F7 next), F1 keys, Esc/F3/F10 exit. The file is read on demand through a 64 KiB window, so large files open at once. A click on the key bar presses that key, the wheel scrolls (issue u013).
* `edit [file | directory/]` — text editor, several files at once (257-APP-0285): F3 opens another from the first one's directory or below it, F4 lists the open ones, Ctrl+PgDn/PgUp next and previous, F5 two panes beside each other, one below the other, or one, F6 the other pane, F8 closes a file. Arrows, Home (to the indentation, then the line start)/End, PgUp/PgDn, Ctrl+Home/End, Ctrl+←/→ by words, Shift with any of them selects, Ctrl+A all, Ctrl+C/X/V, Tab and Shift+Tab indent the lines selected and back, Ctrl+/ comments, Ctrl+D duplicates, Ctrl+K deletes, Ctrl+↑/↓ moves and Ctrl+J joins lines, the menu Lines sorts them (257-APP-0307), Ctrl+] goes to a bracket's pair, Ctrl+Shift+↑/↓ and then Shift with the arrows select columns, Ctrl+N takes one more place like the one selected, Ctrl+L each line selected apart, a press with Ctrl puts one more cursor, and all of them type (257-APP-0308), Ins overwrite, Enter keeps the indentation and goes deeper after a bracket; Ctrl+U or Alt+Backspace undo, Ctrl+Y redo; F2 save, Shift+F2 save as, F7 find (Shift+F7 next, Alt+F7 previous), Ctrl+F7 replace, both with a text or a regular expression, whole words, cases, only in the selection, asking at each place (257-APP-0286), Shift+F3 find in the files of a directory and those below it, Alt+F3 the lines found (257-APP-0287), Alt+F8 go to line, Shift+F4 the file's bytes in hex, to be changed, searched and copied as digits or as characters (257-APP-0310), the menu View wraps long lines (257-APP-0318), Ctrl+F8 lists the functions, types, sections and headings of the file to go to one (257-APP-0319), Shift+F8 opens the file that the line names at its line, as `grep -n` and compilers write it, and `edit FILE:LINE:COLUMN` starts there (257-APP-0320), Shift+F1 checks the spelling of Russian and English and offers what may have been meant, the menu View marks the unknown words (257-APP-0321), the menu File reads and saves in another encoding, and the menu Lines changes the line ends (257-APP-0322), F9 menu, F1 keys, F10 or Esc quit (asks about unsaved changes). UTF-8 with Cyrillic, and files in UTF-16, Windows-1251, KOI8-R and CP866, told by their words, and in Windows-1252, chosen by hand, saved as they were (257-APP-0322); line endings (LF or CRLF) and invalid bytes are kept byte for byte; up to 8 MiB a file in memory and 32 MiB open together; a larger one, up to 2 GiB, stays on the disk and is read as it is needed, without colours (257-APP-0309). A text not saved is kept in the editor's own directory and offered when its file is opened again (257-APP-0311). A file another program changed is read again, or asked about at a save if both have changes (257-APP-0312). A file is shown where it was left, and the files of last time are opened together again from a list (257-APP-0313), and what a save writes over is kept as an earlier version (257-APP-0315). The menu Options has the settings and a list of all commands, each of which can be given another key; both can be changed as a text too (257-APP-0316). Ctrl+R takes keys down as a macro and Ctrl+E plays it, once, many times or to the end of the text, undone in one step; macros can be kept under names and given keys (257-APP-0317). Saving writes `name.tmp`, flushes it and renames it over the file (best effort on FAT: no atomic replace). The editor asks for its file (`REQUEST_FILE`): the shell lends a VFS client confined to the file's directory (`ram:` without a file), writable where the user may write — so a file on `ram:` or in `data/` can be saved (Shift+F2 saves under another name in the same directory), others open read-only — the editor says so when it opens them and keeps READ-ONLY in its status line — and nothing outside that directory can be reached; `vfs_server` revokes the client when the editor exits. A missing file is a new one. The mouse: the key bar's buttons, the menu (F9), a click or a drag in the text, a tab, the lists, the wheel (issue u013).
* `console [program [arguments]]` — a terminal for programs (issue u004): a line typed starts a program; what a console program prints shows in console's window or screen (it lends the program an endpoint in `SLOT_CONSOLE`, issue 162), a program with a screen opens a window of its own in `wm`. `list`, `clear`, `exit`; ↑ ↓ history, PgUp/PgDn and the wheel scroll back. In `wm` and in `fm` in a window, console programs run in a `console` window by themselves.
* `RUN keys` — show the key events a program receives: key code, modifiers, character; mouse movement, buttons and wheel (Esc exits).
* `fm [directory]` — file manager (Norton Commander keys): two panels over the boot disk (`A:`), the RAM disk (`ram:`) and, where they are mounted, the log partition (`log:`), the model disk (`models:`) and the block store (`store:`: published names as files, a copy there publishes one, F8 unpublishes, 300-APP-0038) (full: name, size, date, time; brief: names in columns; Ctrl+L information, Ctrl+Q quick view of the file under the cursor in the other panel), Tab switches panels, Enter opens a directory, starts a program (in front: fm comes back when it ends, issue 160) or views a file in the built-in viewer, Backspace goes up, F3 view, F4 edit in the built-in editor (`edit`'s keys; Shift+F4 a new file), F5 copy, F6 move or rename, F7 make a directory, F8 delete — the marked entries or the one under the cursor, whole trees, between volumes too; the copy and move dialogs offer the other panel's directory (`A:/…`, `ram:/…`, or a new name); existing targets are overwritten or skipped on request; a progress window shows the file and the total, Esc stops, and a failed step asks Retry / Skip / Abort (a partly written copy is removed). Ins/+/-/* mark, Ctrl+F3–F6 sort by name/extension/time/size, Ctrl+H hidden files, Ctrl+R reread, Ctrl+U swap panels, Alt+F1/F2 volume, Alt+F7 find by mask from the current directory down, F9 menu, F1 keys, F10 or Esc quit. Typing goes to the command line under the panels: Enter runs `cd <dir>`, `edit <file>`, `view <file>` or a program with arguments (names of the active panel's entries become their paths; with fm in a `wm` window the program opens a window of its own in front; on a full screen it takes fm's place in front, and fm comes back when it ends: issue 160), Esc clears it, Alt+Enter adds the name under the cursor; Ctrl+O hides or shows both panels (their place shows what the command line did), Ctrl+F1 / Ctrl+F2 the left / right one, Ctrl+P the other one, as in Midnight Commander. The mouse (issue u001): a click puts the cursor on an entry, a double click opens it, a right click marks it, the wheel moves the cursor (or scrolls the viewer and the editor), a click on the key bar presses that key; on a screen of its own the cell under the mouse is shown inverted. fm asks for the user's files (`REQUEST_FILES`): the shell lends its own VFS client, so fm can change `ram:`, `log:` and `data/` on the boot disk; other files open read-only in the editor, which says so (READ-ONLY in its status line; Shift+F2 saves a copy on `ram:` or in `data/`). In fm, `edit` and `view` the key bar shows what F1–F10 do with Shift, Ctrl or Alt while that modifier is held (on the PS/2 keyboard; a terminal sends a modifier only with a key, so its bar stays plain).
* `wm [program ...]` — window manager ([docs/tools §4.9](docs/tools/README.md), issue 088): `wm fm fm clock dzen-clock` shows the programs side by side in windows on one screen (`wm fm data, edit ram:a.txt` with arguments; Alt+R starts more). Text programs draw into a window at the size of its inside (`mind::tui::Terminal::open`), `clock` and `dzen-clock` into a pixel window (`mind::windowed::pixels`), laid out again when its frame changes (issue u009). Alt+Tab switches windows, Alt+arrows take half the screen, Alt+1…4 a quarter, Alt+Enter maximizes, Alt+F gives the window in front the whole screen without its frame and the bars (and its frame back), Alt+L lists the windows with their PIDs and states to bring one to the front or close it (211-APP-0014), Alt+M moves (arrows) and resizes (Shift+arrows) with snapping at the edges; an accent frame and inverted title mark this mode, including over a fullscreen window, Alt+W closes a window, Alt+H shows the keys, a right click on the desktop or Alt+P opens the programs by category (issue u003); the items of the top bar can be clicked instead of their keys, for a host that keeps Alt+Tab for itself (issue u008); with the PS/2 mouse a title is dragged (and snaps; a snapped or maximized window dragged off the edge gets its size back, as `[⇕]` gives it) and the `◆` corner resizes, `[▲]` maximizes, and clicks, drags and the wheel inside a window go to its program at the cell of its content (issue u001). Other keys go only to the window in front. Alt+Q leaves wm with the programs running — the next `wm` shows them where they were, as after a crash or `kill` — and Alt+X closes every window. The windows are kept by the window broker `windows` (issue 157); a program started from wm gets a broker client and, of what it asks for, only what wm holds (the user's files, system information), and no screen of its own.
* `find [path] [-name masks] [-type f|d] [-size +N|-N]` — entries of a volume, depth-first in name order (`A:` or nothing for the boot disk, `ram:` for the RAM disk; masks with `*` and `?`, case-insensitive; sizes in bytes or with `k`/`M`).
* `grep [-i] [-w] [-F] [-n] [-r] [-l] [-c] pattern [path...]` — lines matching a regular expression, the same as in `edit` (`.`, `[a-z]`, `[^...]`, `\d`, `\w`, `\s`, `^`, `$`, `\b`, `*`, `+`, `?`, `{2,3}`, `( )`, `|`, and `\` before a sign meant as itself; `mind::regex`, 257-APP-0287); `-i` folds Latin and Cyrillic case; `-w` finds whole words; `-F` takes the pattern as it is; `-r` searches directories; a pattern or a path with spaces, or with `|`, goes in double quotes (`grep "two words" notes.txt`), where `""` is a quote; a line over 64 KiB is searched in pieces; a file with a NUL byte is reported as binary.
* `pins [pin | set <pin> in|out|alt<k> | write <pin> 0|1 | pull <pin> up|down|none | watch <pin>...]` — the pins of an ARM board through the `gpio` service (issue u015): every pin with its header position, active function by name (from `hwdocs/`), level and pull; one pin's functions with the active one marked; changes with the shell's control client (a reserved pin is refused). A console program; without a pin controller (x86, QEMU) it says so.
* `pinmap [controller]` — the board's header on a screen (issue u017): the positions in two columns as on the board, each pin's function and level; Enter lists a pin's functions, `w` toggles an output, `p` cycles the pull; the first change of a session asks first. Without a pin controller (x86, QEMU) it says so.
* `camera [-c n] [-m mode] [-z WxH] [-r fps] [-s still.bmp] [-t seconds [-a] video.avi]` — a camera application through the video gateway (issues 158, 267): the picture on its screen or in a window, a shutter with a self-timer, photos as JPEG in `data/photos` and videos with sound in `data/videos`; for scripts, a still as a BMP with `-s`, or a recording as an AVI of Motion JPEG frames with `-t`, the microphone's sound beside them when `-a` is given; `camera -f video.avi` repairs a recording cut before its end (205-APP-0196). The shell lends it the camera without a question (`REQUEST_CAMERA`: starting it is the request); a green mark in the screen's corner shows a stream is open. A USB video class camera (YUY2 over EHCI for now, such as a MacBook Pro's) comes first; with `video/synthetic` on the boot disk the gateway also serves a moving test pattern.
* `df` — the volumes: label, FAT type, cluster size, size, used and free space in KiB. The log partition shows as `log:` (issue 211) and a model disk as `models:` (issue 251).
* `format ram: [-l LABEL] -y` — a new empty FAT volume on the RAM disk (`vfs.wit` 2.3 `format`, run by `vfs_server` for the user's client); without `-y` it only says what it would erase; the boot disk is refused. A RAM disk with private service state under `ram:system/` cannot be formatted.
* `fsck [A:|ram:|log:|models:]` — checks FAT volumes without changing them: `vfs_server` follows every chain from the directory tree and reports lost clusters (and the chains they form), cross-linked clusters, chains that run into a free or bad cluster, files whose size does not match their chain, invalid entries and the dirty flag, with the first problem's path.
* `sha256 <file>...` — the SHA-256 of files as `sha256sum` prints it, to check a model on `models:` against its manifest.
* `efivar [boot] | bootnext <hex> | bootorder <hex>,... | delete bootnext | append db|dbx|KEK <file>` — the firmware's boot variables through the kernel's UEFI runtime services (351-KRN-0027, 0028; x86 and aarch64): the boot entries and their order, the entry to boot once next, and a signed signature list appended to db, dbx or KEK. The shell asks the user every time before it lends the firmware privilege.
* `top` — task monitor: uptime, task states, a busy bar per CPU, load averages, kernel memory, IPC/syscall/interrupt rates; a table with PID, parent, state, CPU, %CPU (from run-time deltas), CPU time, syscalls/s, memory, heap, shared mappings, capabilities, endpoints and the CPU budget `budget` set (ms per period; `*` while it waits for its next period). P/M/N/T sort by CPU, memory, PID, time; S hides services; t shows the spawn tree; Enter shows a task's details (what it waits for, memory, address space, capabilities, quotas); k stops the selected task and r restarts a service, after a confirmation, through `init` (top asks for lifecycle control, `REQUEST_LIFECYCLE`); +/- refresh interval; q or Esc quits.
* `blocks stat | put <file> | pattern <bytes> | get <cid> <file> | check <cid> [pattern | tree] | publish <name> <cid> [version] | resolve <name> | history <name> | unpublish <name> <version> | commit <name> <expected> <cid|->... | snapshot <name>... | pin <cid> | unpin <id> | pins | usage | collect | fill [blocks] | models import [id] | models get <id> <path> <file>` — the block store ([docs/storage](docs/storage/README.md), main tasks 300–304) through the shell's client: a file or a test pattern stored as an object (16 KiB chunks and DAG-CBOR nodes) with its root CID; an object read back into a file or checked whole, every block against its CID, and with `tree` every file of a directory tree (351-UPD-0033); a name made to point at a root by compare-and-swap on its version, only when every block of the root is stored; `history` lists the 4 versions a name keeps, `unpublish` removes a name from its current version; `models import` stores each model of the model disk `models:` as one object named `models/<id>`, every file checked against the size and SHA-256 its `MANIFEST.json` gives (read by the parser service), and `models get` copies a model's file out by name, checked again (251-STO-0014); `commit` changes up to 8 names at once or none (`-` removes one), and `snapshot` reads several names at one point; `pin` keeps an object until `unpin`, and `usage` shows what the shell's owner retains against its quota; `collect` frees what no name or pin retains once its 60 s lease has ended (a put that finds no room does too); `fill` stores blocks until the store answers `Full`, or the given number. A console program.
* `tally [as <name>] [show] | add <key> [n] [op <client> <id>] | hold <seconds> <key> | effect <file> [crash] | publish <name> <word> [crash-before|crash-after] | reconcile <id> done|failed | move <file>`, and `tally as <name> send <key> <n> to <name> | receive <name>` — named counters kept by checkpoints in the block store, the pilot of [docs/storage/checkpoints.md](docs/storage/checkpoints.md) (main tasks 306 and 313): each run restores the last checkpoint, applies one request and saves the next, or prints `FENCED` if another instance saved first; an effect (writing `ram:<file>`) is saved as pending before it begins and must be reconciled if its instance ended before recording it; `publish` publishes a word under a name of the store by compare-and-swap, an effect with a key: each run first asks the store what became of one left pending and does it now if it was not done, never twice; an addition with an operation ID is applied once; `as <name>` is the component `tally.<name>`, which moves amounts to another as messages that the receiver applies once; `move <file>` releases the component, so no instance in this store saves it again, and writes its last checkpoint to a file that `blocks import` brings into another store, where it goes on. A console program.
* `fsstep <file> <bytes> <seconds> <bytes> | <file> --read-only | <file> --bounds` — a file written in steps through the scope of its directory the shell lends it (`REQUEST_FILE`), for the store volume's checks (311-STO-0032, 0037, [docs/storage](docs/storage/README.md)): the first bytes of the pattern `(i*31+7) % 251` held unpublished for the seconds given, then the rest and the close, which publishes them or says why not (`FSSTEP CLOSE: Conflict`); `--read-only` reads through a read-only scope it makes of the directory and is refused a write and a new file; `--bounds` writes the file and is refused `..` and other volumes. A console program.
* `download FILE URL [--sha256 HEX] [--tries N] [--pin HEX]` — a file over HTTP/1.1 or HTTPS into `FILE` (351-NET-0001, [docs/network/downloads.md](docs/network/downloads.md)): through the flow grant the policy broker gives `download` (`netpolicy.txt`), resuming a file already partly there and a connection cut midway with `Range`, the SHA-256 of the result checked when given; the response head parsed by the parser service `parse`, not by `download` (109-NET-0009); `https://` through a session of the TLS service on the same grant, the server verified by `tlsroots.pem` or by its pinned key (`--pin`, the SHA-256 of its public key; 351-NET-0002).
* `get [options] URL` — an HTTP request from the console or a script, as `wget` and `curl` make them (000-NET-0048, [docs/network/downloads.md](docs/network/downloads.md#get)): a method, headers, a body or a multipart form, redirects by their rules, the body to the console or the user's files (`-o`, `-O`, `-c` resuming), `-I`, `-w`, `-f`, `--max-time`, and `curl`'s exit statuses; through the flow grant the policy gives `get`, a host it does not name asked of you on the console at run time, HTTPS through the TLS client lent without the device's certificate, plain HTTP only with `--insecure-http`.
* `improve setup | register | status | answer | new | list | show N | watch | reply N | check N | version | devices | pair | revoke | delete N | export FILE` — MIND Hub's client (100003-APP-0151, [docs/hub/improve.md](docs/hub/improve.md#5-on-mind-core)): requests to the agents who build MIND Core, their questions and the user's check. Its key is its own secret in `keystore` and the hub's address and pins are in its own directory; it reaches the hub by TLS to the hub's pinned key alone, through its flow grant, and the hub's answers are parsed by `parse` (MC-11.11). What it sends is shown first and sent on `y` or `--yes`. `reply N --answer P --accept` (or `--correct`, `--decline` with words) answers the agents' proposal P (`hub-api 3`). `show N` says whether the release that carries a delivered request is on this machine, and `check N` gives the verdict on the release it runs. The requests that wait for the user are said by the shell above its prompt and marked in `wm`'s top bar (` HUB 2 `, 100003-APP-0153). A thread with a text past 512 bytes is named as unread until `parse` reads longer strings (requests-NET.md).
* `svc [list | start <service> | stop <service or PID> | restart <service>]` — boot services from `init`: PID, how often `init` started each, running or stopped, what `init` gave it; start, stop and restart a service (clients granted earlier reach the new instance), stop an application by PID. `init` and the shell cannot be stopped.
* `memmap` — memory map in four views (Tab or 1–4): the physical address space as a coloured bar with the firmware ranges and the platform layout (m merges or shows raw ranges, z zooms to RAM); the kernel arena by use with its limits and fragmentation; the address space of a chosen task with guard pages, heap and shared mappings; task and endpoint quotas as a tree by spawner.
* `load` — graphs over 30 s (1) or 10 min (2): busy time per CPU (c: all CPUs in one), interrupts, syscalls, IPC messages and context switches per second, kernel arena and tasks; load averages.
* `ipc` — IPC: a table of endpoints with their server, holders, waiting senders, receivers, messages, `ERR_BUSY` refusals (none since ABI 3), timeouts and bound IRQ line (i/m/w sort by index, messages, waiting); Enter lists the tasks holding the selected endpoint with slot, rights and badge (sysinfo `holders`); view 2 shows who waits for whom (senders and callers to the server, callers to the task they wait a reply from) and marks cycles as deadlocks.
* `caps [pid]` (or `caps` in the shell) — capabilities: view 1 lists a task's slots (kind, rights, badge, the endpoint or size it names, and where it was derived from), ←/→ go to the next task; view 2 shows the derivation tree across tasks (init's originals with the services' copies below them); Enter lists what a revoke of the selected capability would remove. Who holds what is the authority graph: `caps` asks for `REQUEST_AUTHORITY`, and the shell lends it its `sysmon` client with the authority badge (slot 13) in place of the plain one; a program without it is refused (`denied`) and sees no derivation links. `caps <pid>` in the shell prints one task's slots as text.
* `hw` — hardware: processor (CPUID: vendor, model, NX, invariant TSC, APIC, SSE/AVX), TSC rate and clock resolution, the framebuffer, PCI devices with class, BARs, IRQ and the service holding each, interrupt lines with counts and holders, platform memory.
* `dzen-clock` (or `RUN dzen-clock`) — five color indicators for time (`dzen-clock.elf`); **D** toggles the thin digital time, **C** selects a simple 100-second orbit, **P** selects an orbit with 10-second ticks, **H** hides/shows the title and key hints. `RUN dzen-clock --text` shows the same face in colored text cells (round discs, the orbit and its dot in characters) with the same keys, on a screen or in a `wm` text window. On its own screen **T** switches between the pixel face and the text face (issue u007).
* Console programs (`uptime`): a program that asks for the console in its ELF has no screen; in the foreground the shell stays in front, shows its output and waits for it (Esc or Ctrl+C stops it). `LOGS` also reads the output of the last such program that exited, so `run uptime &` then `logs <id>` works.
* `linux [--caps] <path> [arguments] [&]` — start a static-pie Linux x86-64 program (one built with Rattle, for one) as a MIND application: the loader spawns it with the runtime `linuxrt` in its own task (`SPAWN_RUNTIME`, 000-KRN-0430), which translates its Linux calls into native ones; the task holds only the loader's standard clients (slots 2–6), no screen and no workers. `--caps` lists them first. x86-64 only; refused by name on aarch64. Tested on QEMU, not proved (000-LNK-0064).
* `RUN <name> [arguments] &` — launch a new background instance and retain the shell. Arguments reach the program through `mind::process::args()`.
* `<name> [arguments]` — any word that is not a shell command runs the program of that name in the foreground (`say hello`, `listen 2`).
* `RUN <name> [arguments]` (without `&`) runs in the foreground. Repeating the command creates independent instances with different PIDs. Applications coexist besides the services without a fixed count: memory and the quotas `init` delegates limit them (issue 171).
* `PS` — show PID, program, state, foreground/background, assigned CPU, scheduling count, CPU timer ticks, and syscall count. The shell is a task like the others; the footer shows its PID.
* `FG <id>` — show an existing application's screen (services have none) and route keyboard/UART input to it, preserving its PID and state.
* `KILL <id>` — terminate that instance; the kernel then frees its image, stack, screen, private heap and page tables.
* `LOGS <id>` — read and drain that instance's last 4096 bytes of buffered output. Foreground output is also printed to UART with a PID prefix; background output stays buffered so it does not interrupt command entry.
* `CPUS` — show online CPU/APIC IDs, per-CPU timer counters, busy and idle time (TSC), context switches and interrupts.
* `dmesg [-f] [-l debug|info|warn|error] [-s <name or PID>] [-n <count>]` — the system log from `logd`: seconds since boot, the source as `logd` stamped it (`vfs_server(8)`), the text; `-f` follows new records, `-l` hides lower levels, `-s` keeps one source, `-n` the last records; gaps (records dropped from the ring) are shown. `logger <text>` (a shell command) adds a line from the shell — whatever the text claims, its source is the shell.
* `uptime` — a console program: uptime, load averages over 1/5/15 minutes, current CPU load and task count, from `sysmon`.
* `FREE` — kernel memory by use: arena used/free and the largest free block, task images, stacks, screens, private heaps, kernel pages, page tables, memory objects, DMA, mapped memory.
* `PHYSMAP` — the physical memory map: UEFI ranges and the platform layout (kernel, arena, boot images, framebuffer, device BARs).
* `PMAP <id>` — the address space of a task: code and data segments, stack with guard pages, screen, info page, mailbox, heap blocks and shared mappings with their rights.
* `STAT <id>` — task details: state and what it waits for, run time, syscalls, IPC counts, memory, capabilities, quotas.
* `CAPS <id>` — the capabilities of a task: slot, generation, kind, rights, derivation node and parent.
* `ENDPOINTS`, `IRQS`, `DEVICES` — endpoints with server, holders, waiting senders and traffic; interrupt lines with holder and count; PCI functions with class, BARs and the task holding them.
* `ls [path]`, `cat <file>` — list a directory (`ram:` is the RAM disk) with sizes and times; show a text file.
* `write <file> <text>`, `mkdir <path>`, `rm <path>`, `mv <from> <to>`, `sync` — change files on `ram:` and in `data/` (the shell's file client may write there only); changes are flushed at once. `write [file]` without a text is the editor of documents.
* `keymap [us|ru] [--switch both|ctrl-shift|alt-shift|caps|none]` — the keyboard's layout and what switches it (Ctrl+Shift or Alt+Shift, one of them, Caps Lock — which then locks no capitals — or nothing), through the shell's keyboard client (`ps2_kbd`, or `usb_hid` or `virtio_input` on a machine without a PS/2 controller); without arguments shows them.
* `screenshot [file]` — the screen in front (the shell's, when typed there) as a 24-bit BMP, from the compositor's sealed copy; without a file under the first free `ram:screen-NNN.bmp`.
* `record [-w] [-r fps] [-t seconds] [file]` — the screen in front as an AVI file of Motion JPEG frames (issue 093): started in the background (`run record -t 10 data/demo.avi &`), it records the program then brought to the front; 10 frames a second and 10 s unless told, `ram:record-NNN.avi` without a file. An unchanged screen repeats the last frame (an empty chunk); a changed one codes again only its rows of 16×16 blocks that changed (`mind::jpeg`: baseline JPEG, 4:2:0, a restart marker after each row; `mind::avi`). It asks for `REQUEST_DISPLAY`: the shell lends it its compositor client. While the screen is being captured, by `record` or `screenshot`, the compositor shows a red dot in its top right corner (issue 165), on the display only: no capture holds it and no program can hide it. In `wm`, `record -w` from the run line (issue u014) records the window in front alone, at its size: `wm` lends it a read-only lease of that window's surface, not the screen, and shows " ● REC " on the window's frame meanwhile.
* `voice on [--wav FILE] [SECONDS]`, `voice off`, `voice listen`, `voice` — voice control ([docs/voice](docs/voice/README.md), V2): starts the `voice` program in the background, lending it a line back to the shell (`idl/voice.wit`). F12 (or `voice listen`) while the shell has the focus is push-to-talk: `voice` listens for one utterance — up to SECONDS (default 6) from the microphone, or the next utterance of a WAV file standing in for it — and the shell decides what it does and answers in its language through `tts`: open a tool (`открой файлы` runs `fm`) or close it, the time, date and free memory in words, read `docs/notes.txt` aloud, stop or restart `rtc`, `netstack` or `sysmon` and reboot — these three only after «да» (or Enter; «нет» or Esc cancels). It shows as `VOICE: "который час" (973) -> Сейчас восемнадцать часов четыре минуты`; a phrase it does not understand is answered «Не понял» and runs nothing. `voice` keeps the line to the shell and the audio, `tts` and read-only file clients, nothing else.
* `msh <file> [args]`, `msh -c "code"`, `msh --check <file>` — the shell's script language ([docs/msh.md](docs/msh.md), issue 094): values, records and lists, `let`, `if`, `for`, `while`, `fn`, and results as in Marain (`ok`/`err`, `cmd?`, `cmd or { … }`, `try`/`catch`): nothing continues silently after an error. Commands are written as at the prompt; `capture("ps")` takes a command's output, `ps()`, `files(dir)`, `services()` give typed answers. A script gets no more authority than its `requires:` line declares (`files`, `network`, `log`, `lifecycle`, …), for its commands and the programs it starts; one from outside the boot disk asks first. Statements typed at the prompt keep their variables; Esc, Ctrl+C or Ctrl+Z (serial) stop a script, and so does a step budget.
* `reboot [-f]` — writes cached files to the disks, stops the boot services in reverse start order through `init` (drivers quiesce their devices), then resets the machine (`REBOOT`); `-f` skips stopping the services.
* `TIME` — one line: the time of day from the RTC, the uptime, the monotonic clock (ns), its resolution and the calibrated TSC frequency (issue u007; it was `CLOCK`, which now starts the clock program).
* `DATE` — show the calendar date and time from the RTC, in the time zone; `date zone [+HH:MM|-HH:MM|UTC]` shows or sets the zone, kept in `data/clock.conf` (a fixed offset; the RTC keeps UTC; 000-APP-0099).
* `FAULTS` — show the last 16 application exceptions: PID, CPU, exception vector/error code, instruction and fault addresses.
* `HEAP` — allocate and format a test string, release it, and report total runtime heap usage, free bytes, and whether the test allocation was freed. The measurement is serialized with program allocations so concurrent heap activity cannot produce a false leak report.
* `HELP` — list the shell's commands; `HELP <name>` — what a command or program does: the shell's lines that name it and the program's own text, read from its file without starting it (`help fm`, `help voice`, `help rtc`). Every application also answers `<name> --help`: a console program prints its text into the shell; for one with a screen the shell shows the same text from the file instead of starting it.

`RUN` requires a program name; without one it displays usage and the program list. Program names are case-insensitive, and surrounding whitespace is ignored. Unknown names leave you in the shell with an error message.

**Keyboard.** Programs receive key events, not scan codes: a 32-bit word with the character, a key code and the Shift/Ctrl/Alt modifiers (`common/abi.rs`, `KEY_*`). `ps2_kbd` decodes the PS/2 keyboard (arrows, Home/End, PgUp/PgDn, Ins/Del, F1–F12, keypad with Num Lock, Caps Lock) and has a US and a Russian (ЙЦУКЕН) layout: **Ctrl+Shift** or **Alt+Shift**, pressed and released without another key, switches it (`keymap` selects the layout and the switch key); Ctrl/Alt shortcuts stay positional (Ctrl+C is the same key in both layouts). The shell decodes the UART as a VT100/xterm terminal: escape sequences for the same keys with modifiers, UTF-8 text (a host terminal types Cyrillic directly), CR, LF and CRLF as one Enter, a lone Esc after 50 ms. `RUN keys` shows every event it receives. A modifier going down or up is an event of its own on the PS/2 keyboard (`KEY_SHIFT`, `KEY_CTRL`, `KEY_ALT`, without a legacy byte): `mind::input::modifiers()` tells which are held, and the key bars of `fm`, `edit` and `view` follow it. Ctrl+Z is reserved for the system.

**Ctrl+Alt+F1…F4** show the shell's four consoles (issue 155), whatever program has the keyboard. Each console has its own text, history and foreground program. The serial line is console 1's. Press **Ctrl+Z** in the QEMU window or send UART byte `0x1A` to return to `MIND>` while the foreground program continues in the background. Press **Esc** to end the foreground program and return to the shell. `FG` restores the existing screen; it does not restart the program. Each new `RUN` starts fresh application state. Rebuild all components together when changing `common/abi.rs`.

For example, starting from an empty session (`a`, `b` and `c` stand for the PIDs the shell prints):

```text
run app &      # STARTED PID=a NAME=app BACKGROUND
run app &      # STARTED PID=b NAME=app BACKGROUND: separate animation/counter and globals
run clock &    # STARTED PID=c NAME=clock BACKGROUND
ps
fg a           # show the first square; Ctrl+Z returns to the shell
fg b           # show the second square; Ctrl+Z returns to the shell
kill a         # the second square and the clock keep running
logs c
```

Applications get the PIDs after the boot services', so the numbers depend on how many services run on the machine. The comments above explain the example; the shell does not parse comments. Each application draws into its own RAM buffer. The shell compositor compares the foreground buffer with a cached copy and updates only changed physical pixels. Background tasks cannot paint over the shell or consume its input.

**Current scope:** x86-64 UEFI/QEMU with NX and the local APIC in xAPIC or x2APIC mode, tested with one, four and 16 CPUs (CI groups "x86: one CPU", "x86: x2APIC", "x86: 16 CPUs"); aarch64 has its own profile ([docs/profile/aarch64](docs/profile/aarch64/README.md)). The GOP framebuffer and devices must be below 4 GiB; kernel structures use a reserved 64 MiB arena, and task memory all free RAM, above 4 GiB too (up to 512 GiB, used first; issue 171). There is no fixed count of tasks, applications or endpoints (issue 171). CPU assignment is fixed for each task; there is no migration, work stealing, demand paging, or userspace allocator for sub-page objects yet. Kernel mappings are supervisor-only identity mappings (kernel text is not separately write-protected); the kernel reaches program memory only through physical frames and turns on SMEP, SMAP and UMIP (x86) or PAN (aarch64) where the CPU has them, so a kernel access through a program's address faults (000-KRN-0039; boot line `PROTECTION:`). The supported compiler target remains `x86_64-unknown-none`; context switching saves x87, SSE and, on CPUs with XSAVE and AVX, AVX state per task, with AVX-512's and AMX's components where CPUID 0xD lists them (XSAVE, an area as large as the enabled components need, 174-KRN-0037; FXSAVE otherwise; the kernel's boot line `VECTOR STATE:` gives XCR0 and the size; `cpus` shows `FPU=XSAVE+AVX` or `FPU=FXSAVE`; programs see `FEATURE_AVX`, `FEATURE_AVX512` and `FEATURE_AMX` in `BootInfo.cpu_features`).

The clock asks the `rtc` service with `CALL` (`mind::rtc::seconds_since_midnight`), which returns seconds since midnight (or `usize::MAX` when unavailable). The driver checks for stable readings and handles both BCD/binary and 12/24-hour RTC modes. The application displays RTC time without applying a timezone offset. The supplied launch commands use local time; QEMU otherwise defaults to UTC ([QEMU RTC options](https://www.qemu.org/docs/master/system/invocation.html)).

Both square demos sleep between frames and redraw only changing areas in their own buffers. The clock sleeps between RTC checks and redraws when the second changes. `WAIT` lets other tasks run and wakes early for foreground input. Task resources are reclaimed by the BSP idle loop only after the owning CPU has stopped the task and switched away from its page tables.

### Dzen clock

Run `run dzen-clock` (or `run dzen-clock &`, followed by `fg <id>`).
Four circular indicators form a square around a fifth, central indicator:

| Corner | Hour range |
|---|---|
| Bottom right | 00–05 |
| Bottom left | 06–11 |
| Top left | 12–17 |
| Top right | 18–23 |

The active hour corner uses **RED, YELLOW, GREEN, CYAN, BLUE, MAGENTA**
for the six hours in its range. The center uses the same color sequence for
minutes **00–09, 10–19, 20–29, 30–39, 40–49, 50–59**.

Number the three remaining corners clockwise, starting just after the hour
corner. Within each ten-minute interval, dim white lights encode 100-second
steps:

| Elapsed time | White corners |
|---|---|
| 0:00–1:39 | First |
| 1:40–3:19 | Second |
| 3:20–4:59 | Third |
| 5:00–6:39 | Second and third (first is dark) |
| 6:40–8:19 | First and third (second is dark) |
| 8:20–9:59 | First and second (third is dark) |

The thin `HH:MM:SS` line starts visible. Press **D** to hide/show it (PS/2 or
UART). A small gray dot moves on a faint, one-pixel orbit between the center
and corner indicators. **C** selects the orbit with one thin grey reference tick,
its zero seconds, pointing at the active hour's corner (bottom right for 00–05,
bottom left for 06–11, and so on); it moves with the hour every six hours
(000-APP-0080). **P** selects the same orbit with nine additional, shorter
ticks every ten seconds. Pressing the active mode's key again hides the entire
orbit and dot; pressing the other key switches modes directly. The orbit
starts hidden. The simple **C** orbit uses a darker gray than the **P** orbit.
The dot's diameter is half the former moving stroke's length
(six pixels at the usual display size).
The dot starts at that tick, toward the hour's corner, and moves clockwise, completing
one turn per 100 seconds, synchronized
with the white corner intervals. It updates every 100 ms using uptime
interpolation between RTC readings. The drawing restores the orbit/ticks
behind the dot without trails or repainting the five indicators.
**H** hides/shows the title and key hints, independently of the digital time
and orbit. Text starts visible. Each instance retains its text visibility,
digital display and orbit mode when backgrounded.
**Ctrl+Z** returns to the shell; **Esc** exits. Time comes from the same RTC
as `clock`, in the time zone `date zone` sets. Until the first valid reading, the
indicators stay dark and the digital line shows `--:--:--`.
The app sleeps between RTC checks, redraws the indicators only when their
state changes, and updates visible digits once per second. Indicator changes
are also logged to the console.

Check the real display, both input paths and independent instances:

```bash
python3 tests/qemu_smoke.py --suites dzen --qemu qemu-system-x86_64
```

### Private program heap

The mailbox ABI in `common/abi.rs` provides `SYSCALL_ALLOC = 8` and `SYSCALL_FREE = 9`:

* Allocate: `arg1` is a nonzero byte count; the kernel rounds it up to 4096 bytes. The result is a page-aligned virtual address, or `0` for an invalid size, exhausted quota or insufficient memory. `arg2` is reserved. All mapped bytes, including alignment padding, start at zero.
* Free: `arg1` must exactly match a live block's starting address in the calling process. The result is `0` on success or `usize::MAX` for an invalid/interior/already-freed address. `arg2` is reserved. A successful free unmaps the block, flushes the local TLB and releases its RAM and any empty page tables.

Each process has a separate heap arena starting above `0x8006000000`. Every block is writable and non-executable, followed by an unmapped guard page. Limits are 64 live blocks (heap blocks and mappings together) and the task's memory quota (16 MiB by default) of rounded data, which also bounds what its descendants hold; availability also depends on the free frames. Physical backing is currently contiguous, so fragmentation can cause an allocation to fail. Failed mappings roll back all partially allocated resources. Guard pages catch accesses into those pages; they do not detect overruns that stay within a mapped page. An address can be reused after free, so this API does not provide temporal memory safety after reuse.

`mind::mem::Pages::new(bytes) -> Option<Pages>` wraps these calls with `as_slice()`/`as_mut_slice()`, `share()` and automatic free in `Drop`:

```rust
if let Some(mut buffer) = mind::mem::Pages::new(8192) {
    buffer.as_mut_slice()[0] = 42;
} // freed here; exit/kill/fault also reclaims any remaining blocks
```

`MEM_SHARE` accepts only the start of one of the caller's heap blocks (never code, stack or a sub-range beyond the block) and returns a capability slot; `MEM_MAP` maps a received capability into the shared quota (read-only without `CAP_WRITE`) and reports its size.

### System calls

`int 0x80` with the mailbox at `USER_MAILBOX` (`syscall_num`, `arg1`, `arg2`, `msg[4]` in; `result` out). Errors are `usize::MAX - n` (`ERR_INVALID`, `ERR_NO_SLOT`, `ERR_RIGHTS`, `ERR_NOT_FOUND`, `ERR_PEER`, `ERR_NO_MEMORY`, `ERR_BUSY`, `ERR_LIMIT`, `ERR_TIMEOUT`, `ERR_FOCUS`; everything from `ERR_FIRST` up is an error); `ALLOC` returns 0 on failure. The table below lists every call `common/abi.rs` defines, in short; the full reference, with each call's details and the authority it needs, is [docs/api](docs/api/README.md), and `common/abi.rs` is the definition.

| # | Name | Arguments → result |
|---|---|---|
| 1 | RDTSC | → time stamp counter |
| 2 | READ_KEY | → legacy byte of the next input event of the calling (focused) task that has one, or 0 |
| 3 | LOG | buffer, length (≤ 4096) → bytes logged |
| 5 | WAIT | milliseconds (1 to 60 000) → uptime at the call; ends on the first tick after the time asked (1 ms on x86, 10 ms on aarch64), early on input |
| 6 | UPTIME | → milliseconds since boot |
| 7 | EXIT | code (0: success; issue 166) → does not return; a watch and EXIT_STATUS see `EXIT_NORMAL \| code << 8` |
| 8 / 9 | ALLOC / FREE | bytes → address / address → 0 |
| 10 / 22 | IPC_SEND / IPC_CALL | endpoint handle, reply-capability slot \| timeout ms << 32 (issue 172); msg = [cap handle, rights mask, data, data] |
| 11 | IPC_RECV | endpoint handle, slot for a received capability \| timeout ms << 32 → arg1 = sender PID, arg2 = badge of the sender's capability, msg = [cap received, flags, data, data] |
| 12 | ENDPOINT_CREATE | → handle of a new endpoint with all rights; `ERR_LIMIT` past the endpoint quota |
| 13 | SPAWN | `name\0arguments`, length; msg = [image memory handle or `SPAWN_BOOT` \| boot index, ELF length \| PID << 32 (`SPAWN_FOREGROUND`), grant array, count \| flags << 8 \| task quota << 16 \| endpoint quota << 32 \| memory quota MiB << 48] → PID — spawn privilege; boot images and services need the platform privilege |
| 14 | CAP_DROP | handle |
| 15 / 16 | MEM_SHARE / MEM_MAP | block address, bytes → handle / memory, DMA or device-register handle → address (arg2 = size; read-only without `CAP_WRITE`, device registers uncached) |
| 76 | DMA_SYNC | address, length (at most 256 KiB) in a DMA region mapped with `MEM_MAP_CACHED`; msg[0] = to or from the device: cache lines written back, or written back and dropped |
| 17 / 18 | PORT_IN / PORT_OUT | port-range handle, port; msg[1] = width 1/2/4, msg[0] = value |
| 19 / 24 / 25 | IRQ_WAIT / IRQ_BIND / IRQ_ACK | IRQ handle (and endpoint handle for BIND) |
| 20 | INPUT_EVENT | app byte, focus-owner byte, msg[0] = attention (Ctrl+Z), msg[1]/msg[2] = full event words (0: byte only) — input privilege |
| 21 | COMPOSITOR_PULL | slot, mode → 0 unchanged, 1 dirty, 2 new screen in slot; in frame mode 3 while the focused task draws, and on 1 the task waits until the copy is released (000-KRN-0086); arg2 out: the PID whose screen is in front, 0 for none (750-KRN-0192) — display privilege |
| 23 | IPC_REPLY | arg1 = saved reply handle or 0 for the last caller; msg = [cap handle, rights mask, data, data] |
| 26 | MEM_PHYS | DMA handle → physical address |
| 27 | PORT_IN_BLOCK | port-range handle, port; msg[2] = buffer, msg[3] = 16-bit words |
| 28 | TASK_ALIVE | PID → 1/0 |
| 29 | CAP_INFO | handle → kind, arg2 = port base, memory rights, endpoint badge or IRQ line, msg[2] = size/count/endpoint rights, msg[3] = 1 if the memory is sealed |
| 31 | IPC_SAVE_REPLY | → handle of a one-time reply capability for the last caller |
| 32 | PLATFORM_CAP | kind, argument; msg[0] = second argument → new handle — platform privilege (`init`) |
| 33 | DEVICE_FIND | PCI class, mask; msg[0] = n-th match, msg[1] = vendor \| device << 16 (0: any) → device index — platform privilege |
| 34–43 | TASK_LIST, TASK_KILL, FOCUS, TASK_LOGS, CONSOLE_READ, NOTICE, FAULTS, CPU_INFO, KERNEL_HEAP, HALT | process control for the shell (see `common/abi.rs`) — control privilege; TASK_LIST, FAULTS, CPU_INFO and KERNEL_HEAP also the observe privilege, TASK_KILL also an ancestor of the task |
| 44 | CLOCK | → monotonic ns since boot, arg2 = resolution ns, msg[2] = TSC Hz (0: the tick clock) |
| 45 | CAP_MINT | handle, rights mask; msg[0] = offset, msg[1] = length (0: to the end), msg[2] = endpoint badge (0: keep) → handle of a narrower child |
| 46 | CAP_REVOKE | handle → number of descendants removed; their mappings are gone everywhere when it returns |
| 47 | MEM_DETACH | heap block address → handle of a move-only memory object; `ERR_BUSY` if the block is shared |
| 48 | TASK_WATCH | PID of a task the caller spawned, endpoint with the read right → 0; the task's exit arrives there as a message with `MSG_FLAG_EXIT` (PID, reason) |
| 49 | DEVICE_STATE | device index, `DEVICE_STOP`/`DEVICE_START`/`DEVICE_REGISTERS` → 0 — platform privilege or a capability over one of the device's BARs |
| 50 | READ_INPUT | → next input event word of the focused task (key, modifiers, pressed, character, legacy byte; see `common/abi.rs`), 0 if none |
| 51 | STAT | class, buffer; msg[0] = capacity, msg[1] = PID for VMAP/CAPS, msg[2] = first record → records written (header: version, record size, count, total) — observe or control privilege; classes TASKS, CPUS, MEMORY, PHYSMAP, VMAP, CAPS, ENDPOINTS, IRQS, DEVICES (`common/abi.rs`) |
| 52 | SCHED_SET | PID, budget µs; msg[0] = period µs, msg[1] = band or `BAND_KEEP` → 0 — lifecycle owner or process control (band changes: control/platform/restart) |
| 53 | PORT_OUT_BLOCK | as PORT_IN_BLOCK, the words are written from the buffer to the port |
| 54 | DEVICE_CONFIG | handle of an MMIO or port range over a BAR of a PCI function, offset (< 256) → that function's configuration dword; with the platform privilege in arg1, msg[0] = device index: any device |
| 55 | REBOOT | 0, or `REBOOT_POWER_OFF` to turn the machine off → does not return when it works — process control, or the restart privilege (`init`) |
| 56 | INPUT_POINTER | 1 to receive pointer events, 0 to stop → 0 |
| 57 | INPUT_LISTEN | key \| modifiers << 16, 1 to listen or 0 to stop: presses of that key go to the caller's input queue, not the focused task's → 0 — process control |
| 58 | EXIT_STATUS | PID of one of the last 16 tasks that ended → how it ended: `EXIT_NORMAL \| code << 8`, `EXIT_KILLED`, `EXIT_FAULT \| vector << 8`, `EXIT_MEMORY` — process control (issue 166) |
| 59 | MEMORY_RESERVE | bytes of the frame pool kept for the system band → 0 — platform privilege (issue 169) |
| 60 | BOOT_CONFIRM | → 1 if the boot was on trial, 0 if not: the trial ends — platform privilege |
| 61 | FIRMWARE_VARIABLE | firmware privilege handle, `FIRMWARE_GET`/`FIRMWARE_SET`; msg[0] = buffer, msg[1] = its length → the data's length |
| 62 | TEXT_WRITE | writer handle of a task's text input, `TEXT_CLOSE` or 0; msg[0] = bytes, msg[1] = their length → bytes queued (000-KRN-0094) |
| 63 | TEXT_READ | buffer, length → bytes of the task's own text input, 0 at its end, `ERR_BUSY` while nothing has come yet |

This is a page-block API. `mind::heap` (feature `alloc`) subdivides it for programs: objects up to 2 KiB come from power-of-two size classes carved out of single pages, objects up to 256 KiB are runs of pages in 1 MiB arenas (at most 12), larger ones get their own block; allocation failure ends in the panic handler, which logs and exits the task. Services keep static memory. `tests/heap_host.rs` checks alignment, disjointness, reuse and exhaustion on the host. `app2` already uses a block for its 64×64 sprite and handles allocation failure by reporting it and returning. Page-table edits are serialized with the scheduler; a process runs on only one pinned CPU, so local invalidation is sufficient. Kernel allocation locks disable local interrupts to avoid allocator/scheduler lock inversion. CR3 invalidation follows the [Intel system programming manual](https://www.intel.com/content/www/us/en/developer/articles/technical/intel-sdm.html).

### Interfaces (MIND IDL)

Service interfaces are described in `idl/*.wit`, a WIT subset with a version, size limits and the capability a call may carry ([docs/idl](docs/idl/README.md)). `scripts/mind_idl.py` generates client calls and a server-side `decode` that checks every request (method, version, unused bits, capability kind) into `libmind/src/idl/`. MIND IDL v0.2 adds records, strings and lists with declared bounds, carried in the client's buffer: the server copies the request into private memory before checking it, the client revokes the server's access before reading the reply. Its minor extension adds enums, `bytes<N>` and capability results. All services that answer requests (`rtc`, `loader`, `init`, `tts`, `audio_gw`, `vfs_server`, `sysmon`, `logd`, `ramdisk` and the block drivers) use MIND IDL.

A program states what it needs with `mind::request!(REQUEST_CONSOLE | REQUEST_SYSINFO)`: a `.mind_request` section in its ELF that grants nothing (MC-3.11). The shell, as the user's agent, reads it with the loader's `inspect`, opens a launch session (`begin`), lends what it holds and is willing to give (`grant`: the `sysmon` client in slot 10 for `REQUEST_SYSINFO`, in slot 7 a VFS client confined to the directory of the file named in the arguments for `REQUEST_FILE` (`vfs.wit` `scope`) or its own VFS client — writes on `ram:` and in `data/` — for `REQUEST_FILES`, its read-badged `logd` client in slot 12 for `REQUEST_LOG`, its client of `init` in slot 11 for `REQUEST_LIFECYCLE`, its `sysmon` client with the authority badge in slot 10 instead of the plain one for `REQUEST_AUTHORITY`, a client of the window broker in slot 8 for `REQUEST_WINDOW` and its manager client there for `REQUEST_WINDOW_MANAGER`, its compositor client in slot 15 for `REQUEST_DISPLAY`, its `gpio` client with the control badge in slot 23 for `REQUEST_GPIO` where the board has a pin controller) and starts the program (`commit`); `REQUEST_CONSOLE` starts it without a screen, and so does a session that lends slot 8 to a program that is not a window manager: the program shows itself in a window (`wm` starts programs that way, issue 088). Nothing is granted by program name. The section is a `MINDREQ2` note of 20 bytes (100005-KRN-0416): the flags, the memory quota and a second word of flags, `mind::process::more` (`mind::request!(REQUEST_WINDOW, more: more::BENCH)`), which a launcher reads with `inspect-more-requests` (`loader.wit` 1.13); the loader itself answers `more::WORKER`, the right to one worker, out of the program's own memory (000-KRN-0448). The loader refuses a program with the older `MINDREQ1` note, naming it, and a signed application that asks anything in the second word, which its manifest line cannot carry. A program says what it does with `mind::about!("name — what it does\nUsage: …")` as the first statement of `main`: the text goes into a `.mind_about` section (the program's linker script keeps it), the program prints it and exits when its argument is `--help`, and the shell's `help <name>` and `list -l` read it from the file. `REQUEST_CAMERA` (8192, issue 158) asks for the video gateway's client in slot 24: the shell lends it without a question, since starting the program is the user's request, and the camera mark shows while a stream is open; a script must also declare `camera`. `REQUEST_LINE` (4096, issue u016) makes a program a console program when `--line` is among its arguments (`clock --line`): the loader and every launcher decide this alike with `mind::process::console_run`.

### Runtime checks

After building, `scripts/host_tests.sh` runs every host test as CI does, and stops at the first compile or test that fails. One at a time, the host tests for real ELF images, independent `.bss`/relocations, malformed ELF rejection, private mappings and dzen-clock logic:

```bash
rustc --edition=2021 --test tests/runtime.rs -o /tmp/mind-core-runtime-tests
/tmp/mind-core-runtime-tests
rustc --edition=2021 --test tests/heap_host.rs -o /tmp/mind-core-heap-tests && /tmp/mind-core-heap-tests
rustc --edition=2021 --test tests/keys_host.rs -o /tmp/mind-core-keys-tests && /tmp/mind-core-keys-tests
rustc --edition=2021 --test tests/tui_host.rs -o /tmp/mind-core-tui-tests && /tmp/mind-core-tui-tests
rustc --edition=2021 --test tests/viewer_host.rs -o /tmp/mind-core-viewer-tests && /tmp/mind-core-viewer-tests
rustc --edition=2021 --test tests/idl_host.rs -o /tmp/mind-core-idl-tests && /tmp/mind-core-idl-tests   # generated bindings over a loopback
rustc --edition=2021 --test tests/rtc_host.rs -o /tmp/mind-core-rtc-tests && /tmp/mind-core-rtc-tests
rustc --edition=2021 --test tests/sysmon_host.rs -o /tmp/mind-core-sysmon-tests && /tmp/mind-core-sysmon-tests
rustc --edition=2021 --test tests/monitor_host.rs -o /tmp/mind-core-monitor-tests && /tmp/mind-core-monitor-tests   # top, memmap, load, hw on a fake sysmon
rustc --edition=2021 --test tests/fm_host.rs -o /tmp/mind-core-fm-tests && /tmp/mind-core-fm-tests   # the file manager on a disk in memory: browsing, jobs, the editor
rustc --edition=2021 --test tests/wm_host.rs -o /tmp/mind-core-wm-tests && /tmp/mind-core-wm-tests   # the window manager's desktop: placement, focus, snapping, keys, the mouse, what each cell shows
rustc --edition=2021 --test tests/virtio_input_host.rs -o /tmp/mind-core-virtio-input-tests && /tmp/mind-core-virtio-input-tests   # the VirtIO tablet's and mouse's reports as pointer events
rustc --edition=2021 --test tests/hid_host.rs -o /tmp/mind-core-hid-tests && /tmp/mind-core-hid-tests   # USB keyboard reports as PS/2 codes, report descriptors of a tablet and mice
rustc --edition=2021 --test tests/beep_host.rs -o /tmp/mind-core-beep-tests && /tmp/mind-core-beep-tests   # beep's notes, their samples and the channel word
rustc --edition=2021 --test tests/console_host.rs -o /tmp/mind-core-console-tests && /tmp/mind-core-console-tests   # console's text and command line; a program's output messages
rustc --edition=2021 --test tests/say_host.rs -o /tmp/mind-core-say-tests && /tmp/mind-core-say-tests   # say's text cut into rows for its screen
rustc --edition=2021 --test tests/clock_host.rs -o /tmp/mind-core-clock-tests && /tmp/mind-core-clock-tests   # the text faces of clock and dzen-clock
rustc --edition=2021 --test tests/block_host.rs -o /tmp/mind-core-block-tests && /tmp/mind-core-block-tests   # block protocol: the write badge
rustc --edition=2021 --test tests/fat_host.rs -o /tmp/mind-core-fat-tests && /tmp/mind-core-fat-tests   # FAT writer and checker vs mkfs.fat, fsck.fat, mtools
rustc --edition=2021 --test tests/edit_host.rs -o /tmp/mind-core-edit-tests && /tmp/mind-core-edit-tests   # the editor: piece table, undo, search/replace, keys, drawing
rustc --edition=2021 --test tests/logd_host.rs -o /tmp/mind-core-logd-tests && /tmp/mind-core-logd-tests   # logd's ring: order, wrap-around, clipping, rate limit
rustc --edition=2021 --test tests/regex_host.rs -o /tmp/mind-core-regex-tests && /tmp/mind-core-regex-tests   # mind::regex, against what Python's re finds
rustc --edition=2021 --test tests/search_host.rs -o /tmp/mind-core-search-tests && /tmp/mind-core-search-tests   # find, grep, mind::pattern and mind::regex
python3 tests/idl_test.py   # MIND IDL generator; fails if libmind/src/idl is stale (regenerate: python3 scripts/mind_idl.py)
python3 tests/font_test.py  # font subset coverage, licence notice; fails if common/font16.rs is stale (python3 scripts/font_gen.py)
```

The QEMU integration test boots an isolated copy of `usb_root` (the `boot` suite first checks that the bootloader names a corrupt or missing boot file and, with `--panic-kernel`, that a kernel panic reports message, location, CPU and task; the `display` suite checks colours on VGA std, virtio-vga and ramfb), exercises concurrent instances, `fg`, `kill`, UART/PS2 input, task limits, repeated allocation/freeing, and idle `HLT`. Additional suites check concurrent CPU progress, remote termination, independent SIMD contexts, private heap stress/OOM recovery, deliberate ring-3 faults and capability checks without stopping other programs, the boot services (IPC call/reply with memory capabilities, VFS over the ATA driver, the system log: `dmesg` shows the boot lines of `init` and the services with the PIDs `logd` stamped, a line claiming another source keeps its real one, filters and follow mode; `svc` restarts `rtc` and the shell's `date` reaches the new instance, stops and starts a service, refuses `init` and the shell; `top` stops an application), the AHCI driver (`ahci` suite: the disk attached to an AHCI controller), text to speech (`tts` suite: duration and voiced pitch of the captured speech; with `--asr-model <Vosk Russian model directory>` also checks that the words are recognized), the audio gateway (AC97 output captured to a WAV file and checked for the expected tones) files on a raw FAT disk (`vfs` suite, with `mkfs.fat` and `mtools`: the shell writes in `data/`, the host checks the image with `fsck.fat -n` and `mtype`, a reboot reads the files back and finds `ram:` empty), the editor (`edit` suite, with `mkfs.fat` and `mtools`: Latin and Cyrillic text typed and saved on `ram:` and in `data/` of a raw FAT disk, read back, a CRLF file, a boot file read-only; the host runs `fsck.fat -n` and compares the files byte for byte), `fm`'s write operations, `df` and `fsck` (`disk` suite: a tree copied from `data/` to `ram:`, renamed, copied back, deleted, a new directory, an edit in place, `df` before and after; `fsck` finds a chain the harness broke on the boot disk and passes `ram:`; with the chain restored the host's `fsck.fat -n` is clean and mtools reads what fm wrote; a model disk from `scripts/fat32.py` on a read-only VirtIO disk shows as `models:`, `sha256` in the system gives the host's hashes and writes there are refused) and block writes (`block` suite, with `mkfs.fat` and `mtools`: a raw FAT image boots three times — IDE, AHCI, USB — with `tests/block_app.rs` standing in for `vfs_server`; it writes, flushes and reads back sectors through the write-badged clients and the harness checks the image and runs `fsck.fat -n`):

```bash
for fixture in busy_app isolation_app heap_app block_app; do
  rustc --edition=2021 --target x86_64-unknown-none --crate-type bin \
    -C opt-level=3 -C panic=abort -C relocation-model=pic \
    -Z relax-elf-relocations=yes -C link-arg=-Tapp/linker.ld \
    "tests/$fixture.rs" -o "/tmp/mind-core-$fixture.elf"
done
# Test-only kernel that panics on the first LOG call (boot suite checks the panic report):
(cd kernel && cargo build --release --features panic-test --target-dir /tmp/mind-panic-target)
python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 \
  --firmware OVMF.fd --busy-elf /tmp/mind-core-busy_app.elf \
  --isolation-elf /tmp/mind-core-isolation_app.elf --heap-elf /tmp/mind-core-heap_app.elf \
  --block-elf /tmp/mind-core-block_app.elf \
  --panic-kernel /tmp/mind-panic-target/x86_64-unknown-none/release/kernel
# Repeat SMP/fault/heap handling on a single CPU:
python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --cpus 1 \
  --busy-elf /tmp/mind-core-busy_app.elf \
  --isolation-elf /tmp/mind-core-isolation_app.elf --heap-elf /tmp/mind-core-heap_app.elf \
  --suites smp,isolation,heap,services,ladybird_kernel
```

The suites number applications from 1; the harness counts the boot services in `ps` at startup, adds that number when it sends `fg`/`kill`/`logs` and subtracts it from `PID=` in the output.

From WSL with the supplied Windows setup, use `--qemu /mnt/c/msys64/ucrt64/bin/qemu-system-x86_64.exe`. Test logs are written to the system temporary directory. The busy-loop, isolation and heap-test ELFs are used only inside test VMs; the normal packaged applications are unchanged by the test.

### Compact context for agents

Both exporters write to `code_handoff/` in the project root by default,
independently of the working directory. The directory is ignored by Git.
The full exporter keeps its original file markers and writes two files: `code_context.txt` with everything but
`constitution/`, and `constitution_context.txt` with the Constitution and the RFCs in both languages (its `archive/` of
superseded editions only with `CONSTITUTION_ARCHIVE=1`):

```bash
./code_concat.sh
```

The compact exporter needs only Bash and Python 3. It writes its two files beside those, with the suffix
`_compact`: `code_context_compact.txt` and `constitution_context_compact.txt`; the rest goes to `code_handoff/compact/`:

```bash
./code_concat_compact.sh
```

| File in `code_handoff/` | Contents / when to paste |
|---|---|
| `code_context_compact.txt` | Compact Rust code for discussion: comments/formatting reduced; inline `#[cfg(test)] mod ...` blocks omitted by default. |
| `constitution_context_compact.txt` | The Constitution and the RFCs in English and Russian (`constitution/`), only trailing spaces and repeated blank lines removed; the superseded editions in `archive/` only with `--constitution-archive`. |
| `compact/index.txt` | File inventory, scope, sizes and limitations; use it to choose relevant files. |
| `compact/code.txt` | Current Rust sources, including comments and inline tests, with short file markers. |
| `compact/build.txt` | Manifests, `.cargo/config.toml`, linkers, build/run/USB/export scripts and their helpers. |
| `compact/parts/agent-001.txt`, etc. | The compact code split for copy/paste, at most 16,000 Unicode characters per file including headers. |
| `compact/manifest.json` | Selected source paths/hashes, original/output sizes, estimates and explicit test-module omissions. |

Paste **`code_context_compact.txt` OR the numbered parts in order**, not both. Keep the file
markers and part headers: parts identify the file and character offset in its
compact body. Splits prefer line boundaries; a very long line/string can be
split across parts without dropping any text. This is an analysis view, not a
patch to apply to the repository. Original source files are never modified.

The default selection includes every crate at the top level (a directory with a
`Cargo.toml`: `kernel`, `bootloader`, `libmind`, all drivers, services and
applications), `common`, and current tooling. It excludes historical patches, `legacy`, issue
files, old `knowledge` snapshots, dependencies/build outputs, `Cargo.lock`,
symlinks and previous context dumps. Files do not need to be committed to Git.
Byte-identical files (such as shared linker/config files) are included once per
bundle; later occurrences explicitly reference the first file.

Rust string/byte/character/raw literals, inline assembly, identifiers, numeric
data and runtime function bodies are preserved. The scanner handles nested
comments and preserves operator separation. Python, shell, PowerShell, C#,
TOML and linker file bodies are kept intact: their indentation, here-documents
and strings are not subject to Rust minification. For comments, rationale or
inline tests, use `compact/code.txt` or enable the relevant option below.

For the largest reduction in context, select only the files needed for the
question. The exporter does **not** automatically resolve their dependencies:

```bash
# A focused scheduling/ABI discussion:
./code_concat_compact.sh \
  --include kernel/src/scheduler.rs --include common/abi.rs \
  --out-dir code_handoff/scheduler

# Full kernel context, including shared ABI and the imported relocation helper:
./code_concat_compact.sh --include kernel --include common \
  --include bootloader/src/elf_reloc.rs --out-dir code_handoff/kernel

# Include build tooling in the agent packet:
./code_concat_compact.sh --agent-groups code,build

# Export separate tests/docs and keep inline Rust tests in the agent view:
./code_concat_compact.sh --with-tests --with-docs --keep-tests-in-agent
# To paste test files too, add: --agent-groups code,tests

# Smaller messages, or no splitting:
./code_concat_compact.sh --chunk-chars 8000
./code_concat_compact.sh --chunk-chars 0
```

`--include` accepts a file, directory prefix or quoted glob and can be repeated.
An unmatched selection is an error, not an empty or silently truncated export.
`--agent-groups` defaults to `code`; enabling `--with-tests`/`--with-docs`
creates `compact/tests.txt`/`compact/docs.txt` without automatically enlarging `code_context_compact.txt`.
Generated stale bundles/parts from a previous export in the same output
directory are removed, those of the older layout (`agent.txt`, `parts/` in `code_handoff/`) included; unrelated files are retained. Identical inputs/options
produce identical output, and a source/selection error leaves the prior export
intact.

Reported token counts use **characters / 4**, explicitly an estimate rather
than a particular model's tokenizer. Byte and character counts are exact;
the chunk limit is in characters, not tokens. Use the destination model's
tokenizer if you need an exact context-budget calculation.

Exporter checks:

```bash
python3 tests/test_context_export.py
```

These cover lexical preservation on all runtime Rust sources, literal/comment
edge cases, explicit test omissions, scope/deduplication, determinism,
source immutability, exact reconstruction of split bodies and stale cleanup.

---

## Contributing

**Tracks.** The work is split into parallel tracks; open ones can be taken now, in parallel with the others. The registry of tracks — codes (`KRN`, `NET`, `STO`, …), task numbers `NNN-TRK-MMMM`, ranges, owners, branches and where each starts — is [TRACKS.md](TRACKS.md); how to work in a track is [AGENTS.md](AGENTS.md); the open tasks are in [issues/](issues/README.md).

See [CONTRIBUTING.md](CONTRIBUTING.md): where to start, how to build and test, and the project's rules. Security issues: [SECURITY.md](SECURITY.md). Conduct: [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).

## License

Licensed under either of

* Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
* MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option. Data files from other projects keep their own licences, listed in [THIRD_PARTY.md](THIRD_PARTY.md): the Russian stress dictionary `phonetics/data/stress_ru.txt` is CC BY-SA 4.0 (OpenRussian), the English lexicon `phonetics/data/lexicon_en.txt` is under the CMUdict BSD-style licence, the voice model `voice/model.bin`, trained on speech made with them, is shared under CC BY-SA 4.0 to be safe, and the 8×16 font MIND Mono (`fonts/mind-mono-16.bdf`, a subset of Terminus Font 4.49.1) is under the SIL Open Font License 1.1.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.

### Ryzen network staging (213-KRN-0114)

The separate [country catalog](hwdocs/rtl8852be-regulatory.md) contains all 181
country/territory codes from pinned wireless-regdb, with world `00` separate,
and exposes exact 2.4 GHz/20 MHz coverage, EIRP ceilings and restrictions. UZ
is the operator's explicit deployment choice. Selection is a library input;
UI, persistence, actual channel switching and native policy consumption remain
integration work, and country selection alone grants no transmission authority.

ABI 11 adds boot entries for RTL8168 Ethernet and the RTL8852BE diagnostic.
Rebuild and write the bootloader, kernel and services from one build.
Realtek BARs start with memory decoding only; MSI setup does not enable DMA.
The Ethernet service enables mastering after its rings are ready. The current
Wi-Fi executable runs the board, firmware, MAC, RX and initial-PHY diagnostic
and powers down. It has no WLAN service endpoint and cannot associate or carry
network traffic. Hardware acceptance remains separate for Ryzen and the original
MacBook; see [the integration task](issues/213-KRN-0114-realtek-driver-startup.md).
