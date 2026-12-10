# Orange Pi 4 Pro / A733: port readiness audit

**Date:** 2026-12-09 · **Audited MIND commit:** `906178513ec0b3b9b15b9fa201e9b7a6cd55859a` · **Recorder:** Codex, for the maintainer's Orange Pi work · **Constitution:** MC-12.1, MC-12.2, MC-12.3; accelerator work also MC-1.5 and MC-5.1.

## Result and evidence boundary

Enough hardware information is now captured to start an A733 port. **MIND has not booted on this board.** Ubuntu's working devices do not establish MIND support. Adding an alias to `scripts/boards.toml` would not make a bootable image.

The inspected board is an Orange Pi 4 Pro, Allwinner A733, 4 GiB RAM, booted from a replacement 32 GB microSD. It runs Orange Pi 1.0.6 Jammy server, Linux `5.15.147-sun60iw2`. The live capture began at `2026-12-09T15:37:28Z`. Its root compatible strings are `xunlong,orangepi-4-pro` and `arm,sun60iw2p1`.

Private raw evidence is saved on the maintainer's workstation under `D:\OrangePi4\mind-port-20261209\`: running DTB/DTS, a parsed DT inventory, Linux/U-Boot configurations, CPU/memory/IRQ maps, clocks, regulators, device bindings, PCI/USB/SDIO inventories, NPU logs, and SHA-256 manifests. It contains device identifiers and is not a repository asset. No firmware, vendor model, private key or SDK binary is added to this repository.

The replacement card passed one F3 capacity probe, offline ext4 checks, original `/boot` and `/usr` file-hash comparison, and a 256 MiB write/read check across a reboot (separate storage validation in `D:\OrangePi4\diagnosis-20261209\`). These observations do not establish long-term media reliability. The former counterfeit 128 GB card is no longer used.

## Findings and ownership

| Finding | Assessment and priority | Work record |
|---|---|---|
| A1. No A733 firmware/image contract | Confirmed, P1. The catalog contains H5 and H618 only; installed vendor U-Boot disables the EFI loader required by MIND's board firmware build. | [205-MOB-0023](../issues/205-MOB-0023-a733-boot-and-device-baseline.md), [PRT request](../issues/205-PRT-0021-orange-pi-4-pro-the-boot-contract.md) |
| A2. Vendor DT cannot be consumed unchanged | Confirmed, P1. UART, interrupt-parent, clocks/pins and watchdog bindings differ; the captured DT also has no `/chosen/stdout-path`. | [PRT request](../issues/205-PRT-0021-orange-pi-4-pro-the-boot-contract.md), [KRN request](../issues/requests-KRN.md#a733-platform-resources-2026-12-09) |
| A3. Storage, networking and display require board-specific integration | Confirmed support gap, P1 for SD/Ethernet, later phases for peripherals. Existing H5/H618 success is not A733 evidence. | [205-MOB-0023](../issues/205-MOB-0023-a733-boot-and-device-baseline.md) |
| A4. NPU executes under Ubuntu but has no MIND runtime/driver | Confirmed, P1 for feasibility work. Native DMA, queue, interrupt, compiler and graph contracts are unresolved. | [178-MOB-0024](../issues/178-MOB-0024-a733-npu-native-path.md), [DRV request](../issues/requests-DRV.md#a733-npu-driver-boundary-2026-12-09), [NRL request](../issues/requests-NRL.md#a733-compiled-graphs-2026-12-09) |
| A5. HUADISK NVMe is not enumerated | Confirmed observation; cause unestablished. PCIe root port exists but no endpoint. The maintainer deferred SSD work until microSD is stable. | Deferred phase of [205-MOB-0023](../issues/205-MOB-0023-a733-boot-and-device-baseline.md) |

## Boot and platform contract

The vendor's installed `/usr/lib/u-boot/platform_install.sh` writes `boot0_sdcard.fex` at **8 KiB**, and `boot_package.fex` at **16,793,600 bytes** (`8 KiB * 2050`). The current Ubuntu partition starts at **32 MiB**. MIND's H5/H618 partition starts at 4 MiB: reusing that layout would overlap this vendor package. This is a read-only inspection; no SPI or boot sectors were written during this audit.

The installed `sun60iw2p1_t736_defconfig` has `# CONFIG_EFI_LOADER is not set`. `scripts/board_uboot.sh` requires `CONFIG_EFI_LOADER=y`. The first port decision is an A733 firmware build that supplies MIND's UEFI handoff, or an explicitly designed alternative loader contract. Merely changing the config flag is not established to work. DRAM initialization, BL31/secure-world reservations, other firmware payloads, source versions and redistribution terms must be accounted for before image publication.

The installed U-Boot enables USB storage and EHCI but disables xHCI; its package contains `usb0` in `boot_targets`. This is configuration evidence only: an actual USB boot has not been tested. Linux's working USB controllers do not establish firmware USB-boot support.

The live DT describes:

- Six Cortex-A55 and two Cortex-A76 CPUs, all online in Ubuntu; MPIDRs `0x000` through `0x700` in steps of `0x100`; PSCI 1.0 via `smc`.
- RAM `[0x40000000, 0x140000000)`: 4 GiB, partly above the 32-bit address range. A BL31 reservation occupies `[0x48000000, 0x49000000)`; the complete firmware memory map, other reservations and runtime allocations must also be respected.
- GICv3 distributor `0x03400000`, redistributors `0x03460000`; vendor redistributor length `0xff004` needs validation. The root interrupt parent is `allwinner,sunxi-wakeupgen`, which in turn points to the GIC.
- An ARM architectural timer, with a 24 MHz DT clock frequency; its usable interrupt mapping must be checked with the interrupt hierarchy.
- UART0 at `0x02500000`, compatible `allwinner,uart-v100`, DT SPI 2. `common/fdt.rs::console_with` recognizes neither that string nor an absent `stdout-path`. Register layout and UART clock must be verified before selecting the 16550 implementation.
- `common/fdt.rs::interrupt` accepts only a direct GIC parent. Devices below the vendor wakeup controller do not satisfy that check. A transparent interrupt mapping must be established from source/hardware, not guessed.
- CCU `0x02002000`, R-CCU `0x07010000`, CPU PLL `0x08870000`; pin controllers `0x02000000` and `0x07025000`. These have `sun60iw2` bindings absent from the current board catalog.
- Watchdog `0x02050000`, `allwinner,wdt-v103`, differs from the currently recognized `sun6i-a31-wdt` binding.

An early UART trace from reset through firmware handoff has **not** been captured. CPU entry level, firmware-provided framebuffer and a usable UEFI memory map remain acceptance evidence to obtain.

## Peripheral inventory

“Bound” below means Linux selected a driver, not that a physical acceptance test passed. DT-only nodes may describe optional or unpopulated hardware.

| Device | Observed hardware/binding | Evidence and MIND work |
|---|---|---|
| microSD | `0x04020000`, `allwinner,sunxi-mmc-v5p3x`, SPI 161, four-bit bus | Ubuntu boot and storage validation pass. Review controller revision, reset/clock/pin setup, DMA and cache ownership for MIND. |
| eMMC | DT `0x04022000`, `sunxi-mmc-v4p6x`, SPI 163, eight-bit bus | Controller declared; no eMMC medium detected. No eMMC boot claim. |
| Ethernet | GMAC `0x04500000`, `allwinner,sunxi-gmac-210` / `snps,dwmac-5.20`; Linux `dwmac-sunxi`, ethtool `st_gmac`; PHY ID `0x4f51e91b` | Ubuntu 1 Gbit/s full-duplex link, SSH and gateway ping work. Audit PHY timing, descriptor format, DMA and interrupt mapping; not an automatic reuse of `sun8i_emac`. |
| Wi-Fi | SDIO `0x04021000`, SPI 162; IDs `c8a1:0082`, `c8a1:0182`; AIC8800-family modules | Drivers bound and scanning observed; association/data throughput not validated. Needs SDIO transport, firmware provenance, radio protocol and regulatory policy. |
| Bluetooth | HCI UART and `aic8800_btlpm` | Controller present; pairing and traffic untested. Needs transport, firmware and host-stack integration. |
| USB | EHCI/OHCI and xHCI root hubs; Logitech receiver on EHCI | Enumeration observed. Validate every physical port, PHY/power control, HID and storage; xHCI support alone does not cover the USB2 path. |
| HDMI/display | Linux DRM connected/enabled, monitor advertises 1366x768; Ubuntu console seen | Firmware framebuffer handoff and native display/clock/PHY support still needed. H5/H618 compositor results do not transfer. |
| GPU | `img,gpu` at `0x01800000` | DT/platform device present, no bound GPU driver in the capture. No GPU execution test; support and firmware/runtime availability remain unestablished. |
| Video engine | `sunxi-cedar-ve` / `sunxi-cedar-ve2`, Linux drivers bound | Codec operation not tested. Separate from GPU, NPU and display scan-out. |
| NPU | `allwinner,npu`, VIPLite / `vipcore` | Three hardware inferences succeed under Ubuntu; details below. No MIND execution. |
| PCIe / NVMe | `sunxi-pcie-v300-rc` at `0x06000000`; root port `1f6d:abcd` only | No HUADISK endpoint or NVMe block device. Do not select it as the port's first boot medium. |
| Audio | ALSA HDMI and `sndi2s4`; ES8389 bound on I2C7 address `0x10` | Playback/capture devices listed; physical audio not tested on this board. H5 microphone/tone results are unrelated. |
| Power | AXP8191 bound on I2C13 address `0x36`; clock/regulator state captured | Requires board-specific voltage/reset sequencing and thermal limits. AXP515 also appears in DT, but was not confirmed as a bound device. |
| RTC | HYM8563 on I2C15 address `0x51` | Linux RTC accessible. Kernel asks for `rtc1` at boot while only `rtc0` exists; `hctosys=0`. Account for this configuration mismatch, not a demonstrated RTC hardware failure. |
| IOMMU | `allwinner,iommu-v20`, `0x03900000`, SPIs 170/171 | Binding present. Not evidence of an ARM SMMU or NPU DMA isolation; the NPU node has no `iommus` property. |
| Header I/O and optional peripherals | GPIO/I2C/SPI/PWM/UART, camera/DSI and IR-related DT declarations | Need schematic-to-connector mapping and attached-device tests. No claim that every enabled DT node is populated. |

## NPU baseline and native requirements

The installed kernel module is `vipcore`, exposes `/dev/vipcore`, and reports VIPLite `2.0.3.0-AW-2024-05-29`. The sample's userspace runtime reports `2.0.3.2-AW-2024-08-30`. The test reports chip ID `0x1000003b`, one device and one core.

The vendor sample was run in a separate working directory with links to its existing inputs:

```sh
timeout --kill-after=5s 45s /opt/vpm_run/vpm_run \
  -s sample.txt -l 3 -t 5000 -b 0 --show_top5 1
```

Exit status was zero. Linux IRQ 434 (`wakeupgen 65`, `vipcore_0`) increased from zero to three. Individual hardware-profile times were **2924, 2915 and 2945 microseconds**. This small vendor graph has a 224x224x3 quantized input and **two** outputs; these times are not a benchmark for general AI workloads or a confirmation of advertised TOPS. The helper's Top5 output also prints unused `-1` entries for this two-output graph.

**No golden output was supplied** (`golden file count=0`), so this establishes command execution and repeatability, not numerical correctness against a CPU reference. The installed sample README's positional invocation returns usage; `-s sample.txt` is required by this binary. The other YOLO sample lacks its OpenCV 4.5 shared libraries and was not used as evidence.

Relevant artifact SHA-256 values:

| Artifact | SHA-256 |
|---|---|
| Vendor graph `network_binary.nb` | `fc0d50bdc863e4dfc74eef6dad9d34655c560e759a2f426979a01c505fa9b95f` |
| Input `input_0.dat` | `d38c22c2007db314572c9ddfeb513a9f3d11ec99e8deec0f65bc91481502f1b9` |
| `libVIPhal.so` | `648444a26a1aeaec0182c0ba348b7a453134b8ccdf8282a211ce4c0f5e5e51a0` |
| `libNBGlinker.so` | `de93bb4a7d86af67bc4ca597d12228b9b21b062601b18f33ca30393a2af4a842` |

The NPU has MMIO `0x03600000`/`0x1000`, DT SPI 65, power-domain index 4, three reset lines and five clocks. Linux advertises 492, 852 and 1008 MHz operating points; the capture reports 1008 MHz. Its boot log allocates a 4 MiB NPU pool at physical **`0x10d800000`**, above 4 GiB: address-width and cache-maintenance assumptions matter.

The [vendor Linux source](https://github.com/orangepi-xunlong/linux-orangepi/tree/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/npu/aw_nna_vip/vip2) includes an OS-port interface, `vip_drv_os_port.h`, whose inspected header offers MIT or GPL terms. This pinned public source is a **reference**, not an established source match for the installed kernel binary. A complete licensing review of the driver tree, userspace runtime and graph compiler has not been performed.

`libVIPhal.so` imports Linux/POSIX `ioctl`, file operations and pthread mutex functions. Native support needs an OS adapter and an explicit model/runtime contract; copying the Ubuntu shared objects is insufficient. The [vendor manual, section 3.34](https://device.report/m/91197f6046cb59a7032ee5fc45f08cafa9986e213bff7a8abf2d8be2492f23ce) describes the AI SDK and Pegasus graph conversion. Availability, redistribution terms, supported operators, quantization and reproducibility of this toolchain still need checking.

Before a MIND NPU claim: pin the compiler and graph ABI; compare a redistributable test graph with golden CPU outputs; establish device DMA isolation and 64-bit address handling; implement bounded submissions, completion interrupts, cache ownership and reset/cancellation; integrate the accelerator service and CPU fallback. User programs must not receive unrestricted vendor ioctls or command buffers.

## Next acceptance steps

1. Firmware/source inventory and a verified boot contract, including a UART log from reset; a recoverable SD image layout without touching SPI.
2. MIND early console, timer, GIC, memory reservations and eight CPUs, then the shell and microSD storage.
3. Wired networking and Effector/update recovery; physical HDMI/USB acceptance, then Wi-Fi and the remaining connectors. Split each implementation into its owning track's task before code changes.
4. In parallel with boot work, establish the NPU compiler/licensing and golden-model contracts; native NPU execution waits for the platform and DMA/resource grants.
5. Return to PCIe/NVMe only when the endpoint is visible and the maintainer is ready to resume that investigation.

No MIND build, QEMU suite, hardware gate or `fast-test` build was run for this text-only audit. It neither closes task 205 nor task 178.

## Follow-up: sufficient data to begin the first boot (2026-12-09)

Further read-only inspection, retained under `D:\OrangePi4\mind-port-20261209\first-boot-followup\`, narrows the missing evidence:

- The actual SD regions for `boot0` and `boot_package` match the installed Ubuntu 1.0.6 artifacts by SHA-256, at the offsets recorded above. This pins the running inputs, not their reproducibility from source.
- The captured Linux boot log reports all eight CPUs started at **EL1**, firmware PSCI **1.1** and SMCCC **1.2**, GIC redistributors at `0x03460000 + CPU * 0x20000`, and a 24 MHz virtual architectural timer. These observations apply to the vendor Linux boot path, not a replacement UEFI build.
- The live DT timer has **GIC phandle 2 as its direct interrupt parent**. The wakeupgen problem concerns peripheral SPIs; it does not prevent the current FDT reader from identifying this timer's PPI. The vendor [wakeupgen reference](https://github.com/orangepi-xunlong/linux-orangepi/blob/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/irqchip/irq-sunxi-wakeupgen.c) passes SPI specifiers to the GIC unchanged and rejects PPIs. Any resolver must preserve that distinction.
- The vendor [early UART reference](https://github.com/orangepi-xunlong/linux-orangepi/blob/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/uart/early_printk.c) uses 32-bit MMIO with a four-byte register stride, TX at `0x00`, USR at `0x7c`, and TX-not-full bit 1. Linux names UART0 at `0x02500000`, 24 MHz, 115200 8N1. This supports an early transmit path preserving firmware clock/divisor settings; it does not establish the header's physical pinout. The captured UART pin strings are empty.

No additional broad hardware inventory is needed before firmware and early-console implementation starts. The remaining first-boot dependencies are:

1. Exact firmware build/packaging inputs and a working EFI loader or an explicit alternative handoff.
2. Board-revision-specific debug-UART pinout and voltage, a trace from reset, and bootloader `version`, `printenv`, `bdinfo`/load-address information.
3. The memory reservations and DT/entry record at the actual handoff, including the UEFI memory map when that path is used. Linux's `/proc/iomem` is not a substitute.
4. For a usable native SD shell after early kernel entry: MMC v5p3x clock/reset/pins, DMA/address-width/cache and command/IRQ behavior from matching reference material.

At MIND commit `1813ea5d0`, `bootloader/src/main.rs` explicitly permits aarch64 boot without GOP and loads the kernel/system services through UEFI before `ExitBootServices`. A first UART kernel/init milestone therefore does not wait for NPU, GPU, Wi-Fi, audio, NVMe or a complete HDMI driver. Native storage and wired Effector remain part of the later operational milestone in MOB-0023.

### HDMI recovery observation

After the maintainer exchanged monitors, Ubuntu remained reachable but HDMI PHY HPD reported out, the output was disabled, and the framebuffer still held the old 1366x768 mode. A reboot explicitly requested by the maintainer restored **3440x1440 at 60 Hz**, physical HPD in and a powered/locked PHY; the maintainer confirmed the visible image. No failed services or actual storage-I/O error lines were observed. Reboot restored operation; the hotplug cause has not been isolated or fixed. Private before/after logs are in `D:\OrangePi4\diagnosis-20261209\hdmi-hotplug\`. A future A733 display acceptance must include disconnect/reconnect and a change of monitor without reboot.

Later that day, at the maintainer's request, `sapozhkov/ascii-lab-public` commit `d6e51e28144702ba7134d1c520c45d2c5b6d1557` was installed in the board user's home. A local adapter displays its clownfish character grid through Linux fbdev, with two pages and `FBIOPAN_DISPLAY`, on the existing 3440x1440 HDMI mode. Fullscreen playback measured about **29.4 frames/s** and the maintainer confirmed smooth motion and correct proportions. This measurement covers cached playback of a 660-frame, 22-second loop. It is Ubuntu display evidence, not a MIND graphics or live-model rendering benchmark. The upstream repository, Python environment, cache and adapter remain outside the MIND repository; local reproduction instructions are in `/home/un/ascii-monitor/README-monitor.txt` on the board.

## Follow-up: NVMe recovered under vendor Ubuntu (2026-12-09)

The maintainer authorized boot-time Gen1 and power/reset diagnosis. On vendor
`5.15.147-sun60iw2`, `sunxi-pcie` 1.2.3, an overlay set the running PCIe node's
`max-link-speed` to 1. Both the live DT and the bridge's target/link capability
confirmed Gen1, but the boot still ended with `Speed change timeout`, no endpoint
and `PCIE_LINK_STAT = 0`. PCIe/NVMe support is built into this kernel.

The driver-owned PL3 slot-power and PD22 PERST# GPIOs were outputs at high level;
Linux reported enabled 3.3 V/1.8 V regulators and active PCIe clocks. These are
software observations, not voltage/oscilloscope measurements. A controlled retry
disabled LTSSM, held PERST# low for one second with slot power left on, released
it, cleared the timed-out speed-change bit, and enabled LTSSM. Within 100 ms the
link status became `0x13` and an NVMe endpoint appeared. The planned slot power
cycle was not needed and was not executed.

A second boot isolated the recovery further: clearing bit 17 at DBI `0x0600080c`
alone did not recover the link within five seconds. Toggling LTSSM enable bit 0
at `0x06400c00` after that clear did, without changing the power/reset GPIOs.
This establishes a working retry for this configuration; it does not establish
the exact original PHY/link-training failure or all SSD compatibility.

The endpoint is Realtek **10ec:5765**, model **HYV128X3(XT)**, firmware **VC400618**,
capacity **128,035,676,160 bytes**. No partition table or filesystem was reported.
SMART reported no critical warning, media/data-integrity errors or error-log
entries. Read-only direct transfers of 512 MiB, 1 GiB and 4 GiB succeeded; the
4 GiB transfer took 21.303 s, about 202 MB/s. No write/format operation was made.

Ubuntu now has a root-owned `/usr/local/sbin/a733-pcie-recover.py` and
`a733-pcie-recover.service`, with the `a733-pcie-gen1` DT overlay. The workaround
checks board compatible, exact kernel release, PCIe compatible, controller ID,
Gen1, an active host, and no existing endpoint before the bounded retry/rescan.
It leaves the regulators, PHY and GPIOs to the installed drivers. It recovered
the disk automatically on two consecutive reboots (boot IDs
`8289b57d-1c81-42af-820f-432265b7c879` and `65a175a2-9316-4288-9a8c-b2a6598c220b`).
This runs after the SD-root kernel starts: **it is not yet an NVMe-root boot
solution or MIND NVMe support**. Gen3, cold power-on, sustained writes, flush and
recovery under load remain untested. Disable the unit and remove the named
overlay from `user_overlays` to return to the original configuration.

The installed [workaround sources](repro/a733-pcie/README.md) are retained here;
private logs are in `D:\OrangePi4\mind-port-20261209\nvme-recovery\`. Relevant external
references, not hardware evidence for our board:
[the matching vendor issue](https://github.com/orangepi-xunlong/orangepi-build/issues/342),
[a Gen1 workaround report](https://github.com/CarterPerez-dev/orangepi-4-pro-nvme-fix),
and [edk2-a733 PCIe source](https://github.com/by-ai-for-ai/edk2-a733/blob/408c9cb091d0aa991b78a20cc8162b4ace385a4d/Platform/OrangePi/OrangePi4ProPkg/Drivers/SunxiPcieDxe/SunxiPcieDxe.c).

## Follow-up: firmware implementation started (2026-12-09)

`tools/a733_firmware/build.py` starts the firmware portion of MOB-0023. It builds
the external EDK2/A733 candidate at pinned source commits and prepares a checked
uImage entry for the vendor U-Boot development path. The build is separate from
the supported-board catalog and performs no deployment. The work is now numbered as
205-PRT-0021 and 205-KRN-0340; PRT/KRN delegated implementation to Codex, retaining
review and landing. The candidate excludes SPI FVB/FTW drivers and uses RAM-only
UEFI variables, because the upstream default persists variables in SPI. The discovered external project reports
working firmware on a 4 GiB Orange Pi 4 Pro, but MIND has not booted through it.
The planned first experiment uses SD chainloading and Ubuntu fallback, not an
SPI write. The candidate built successfully on i9, Ubuntu 24.04/GCC 13.3.0,
through Effector operation `20261209185453.056578657_006315`. The builder
requires the complete 4 MiB volume and the unique entry prologue before wrapping
it for U-Boot. No MIND or UEFI hardware boot follows from this build result.
After the fast-test merge, own-branch `9d90d1bd6` passed six packaging checks and
independent U-Boot `dumpimage` inspection/extraction on i9 (Effector operation
`20261209190006.318750493_006317`). The extracted FD matched byte-for-byte. The
compiled Gen1 overlay matched the deployed DTBO's SHA-256. Firmware artifact
hashes and remaining acceptance steps are in [PRT-0021](../issues/205-PRT-0021-orange-pi-4-pro-the-boot-contract.md).

## Follow-up: continuous monitor animation (2026-12-09)

The private Ubuntu monitor adapter now offers `clownfish-monitor live` and
`clownfish-monitor loop`. Live mode generates randomized steering targets with
continuous position, heading, tail and anemone state, instead of replaying a
22-second recording. Native raster helpers and reduced point sampling sustain
about 19–20 displayed frames/s at 3440x1440; the existing cached mode remains
available at about 29.4 frames/s. The original scripted prey-hunting event is
disabled in live mode. Two queued frames bound memory; a supervised worker
exits with its display service. The upstream tracked files remain unchanged.
A framebuffer screenshot was inspected and service metrics remained stable for
five minutes; later service metrics remained stable beyond ten minutes. The
maintainer then confirmed that the live motion and fish shape look normal on
the attached monitor. This is Ubuntu monitor-demo evidence; no MIND display
claim changes. Sources, build and
control instructions remain in `/home/un/ascii-monitor/README-monitor.txt`.


## Native USB follow-up — 2026-12-10

The [board record](../docs/boards/orangepi4pro-a733-bringup.md#native-usb-console-and-eight-cpus--2026-12-10-20022013-utc)
now records native CH340 enumeration, Effector hello/log and shell commands,
eight online CPUs and recovery after a usb_host restart. The first Live
boot still cannot supply writable data/link. This blocks checked transfers
and is tracked in [the KRN request](../issues/requests-KRN.md#a-scoped-ram-transfer-directory-for-a-live-boot).
Native SD/PCIe, Ethernet, the separate EHCI keyboard receiver and early UART
capture remain separate unfinished items; Ubuntu's NVMe evidence does not
establish MIND storage support.
