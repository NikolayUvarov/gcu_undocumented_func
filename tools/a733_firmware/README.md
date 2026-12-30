# A733 firmware candidate (205-PRT-0021, 205-MOB-0023)

This builds the external EDK2 platform selected for the first Orange Pi 4 Pro
boot experiment. It does not add A733 to the supported board catalog, build a
MIND disk, install firmware, modify Ubuntu, or establish a hardware guarantee.
The boot contract is tracked in `issues/205-PRT-0021-orange-pi-4-pro-the-boot-contract.md`;
the kernel portion is `issues/205-KRN-0340-a733s-device-tree-in-the-kernel.md`.
PRT/KRN delegated implementation to Codex, retaining review and the landing queue.

Run from the track's branch on a build machine, using a fresh work directory:

```sh
python3 tools/a733_firmware/build.py --work /tmp/mind-MOB-a733-build-1 --jobs 2
```

The build needs Git, Python 3, GNU make, a C/C++ compiler, uuid development
headers and an AArch64 GNU cross compiler. EDK2's additional tool dependencies
are reported in `build.log`. Sources and submodules are fetched at pinned
commits; the two platform patches are applied only to that fresh checkout.
The build selects RAM-only variable storage and removes the SPI FVB and fault-
tolerant write drivers from the candidate. Variables do not survive reset; the
platform diff is saved beside the artifacts. This avoids the upstream default
of persistent variables in the board's SPI flash. The upstream bitmap logo
driver is also excluded: its artwork permission names that project, not MIND.
The candidate also keeps the HDMI layer and blender active at ExitBootServices: MIND
continues to draw into the GOP allocation reserved by the firmware. The upstream
Linux-oriented shutdown callback disables that scanout. The display-handoff revision also ran on the board and reached the loader
HANDOVER record. The maintainer later observed the MIND shell on HDMI; a native UART trace remains unavailable. See
the board record below for the exact firmware and test-image hashes.
The upstream deployment script, which contains another board's address, is
never executed.

`artifacts/` contains the patched firmware volume, its CRC-protected legacy
uImage container, the two source license notices and a JSON manifest with source
revisions, toolchain, entry offset and hashes. Nested upstream library test/fuzz
repositories are not fetched; EDK2's direct submodule revisions are pinned by
its source tree. The final empty FDF region explicitly completes the declared
4 MiB volume. The entry match includes the UART `E` write to distinguish it
from later checkpoints that repeat the same UART-address instructions.
The ARM container tag is required by the vendor U-Boot entry; the instructions inside remain AArch64.

The opt-in SD/U-Boot chainload and Ubuntu fallback have been exercised; see the
[board record](../../docs/boards/orangepi4pro-a733-bringup.md) for exact evidence.
The next milestone is native CPU/peripheral validation after the observed HDMI shell. Do not use
the existing H5/H618 card layout for A733: its separate vendor boot package
overlaps that layout. No SPI write is needed for this milestone.

Source: [edk2-a733](https://github.com/by-ai-for-ai/edk2-a733), BSD-2-Clause-Patent,
over [TianoCore EDK2](https://github.com/tianocore/edk2). The build contains no
vendor boot0, ATF or SCP payload; those remain separate from repository/images
until their individual license/provenance boundaries are established.

Run the offline packaging checks on the track branch with:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 tools/a733_firmware/test_package.py
```

These check the container, branch and refusal paths; they do not establish that
firmware or MIND boots. A generated uImage also needs inspection with U-Boot
`dumpimage` and a board-specific handoff run.

## Opt-in first-boot trial (205-PRT-0021)

`prepare_trial.py` takes the saved normal Ubuntu `boot.scr`, the checked
firmware uImage and this board's private DTB. It writes a new, unarmed trial
directory; it does not install anything or write a device. CRC, type, size
and the firmware destination are checked before producing the wrapper.
`--uboot-config` must name the captured U-Boot configuration: preparation
refuses missing required commands. The vendor disables `iminfo`, so the
wrapper checks the loaded image length and enables `bootm` CRC verification
instead. It also refuses a DTB that `fdt addr` rejects.
All assets are files inside the existing filesystem: no partition, boot0,
vendor boot package or SPI region is written by this preparation tool.

The wrapper reads a 512-byte `state` file in `/boot/mind-a733/`. Initial byte
`W` requests a watchdog-only experiment; `E` requests the firmware; anything
else starts the saved `ubuntu.scr`. The wrapper clears a recognized request
and verifies a full 512-byte readback with a zero first byte **before**
loading the firmware or DTB. A missing or invalid input then falls back to
Ubuntu without retrying MIND when the input becomes valid. If the state
cannot be written or verified, Ubuntu starts without an experiment. A
failed write can leave the request on disk. Check the state in Ubuntu
before rebooting in that case.

A watchdog-only trial waits 24 s for a 16 s V103 system reset. If it
returns, the script writes `F` and starts Ubuntu. Run
`python3 -B tools/a733_firmware/test_trial.py` for the host checks. They
exercise the generated script with simulated U-Boot commands. Trial 12
on hardware used the earlier wrapper, which checked the firmware and DTB
before clearing the request.

`probe/` is a separate, experimental AArch64 EFI application. It expects
`BOARD.DTB`, a preallocated 64 KiB `TRIAL.LOG`, and `TRIAL.MODE` on its own
FAT volume. The mode is exactly `probe\n` or `mind\n`. It validates the A733
compatible and eight CPU IDs, checks and reserves every DT reservation,
rounding outward to AArch64 EDK2's 64 KiB reserved-memory granularity,
installs the DT configuration table, and records its entry EL, that EL's
SCTLR/TCR/TTBR0/MAIR and ID_AA64MMFR0_EL1, DT hash,
GOP and a **pre-handoff** memory map. This is not the kernel's final map.
Probe mode then resets to Ubuntu. Mind mode finds exactly one filesystem
whose `MINDTARGET` file is `MIND-A733-VOLUME 1\n`, and starts its original
`EFI/BOOT/BOOTAA64.EFI` with a complete device path. The MIND volume and its
signed manifest remain unmodified. An ambiguous target or failed log flush
refuses the handoff. No successful kernel entry is inferred from `StartImage`.
The MMU registers are read without changing them, before child loading; they
describe the firmware's initial map, not the kernel's eventual configuration.
`test_probe.py` exercises valid snapshots at EL1 and EL2 and both DT refusal
cases under AAVMF/QEMU; this is not A733 hardware emulation.

On the exact A733 SD/CCU/pinctrl nodes, the probe also records the SD clock,
gate/reset, PF0–PF6 configuration, voltage-selection word, controller
revision and retained timing/delay registers (205-MOB-0025). It reads no FIFO
and sends no card command. Controller registers are skipped when the clock
or reset is disabled. These are pre-EBS observations, not post-handoff
storage support or an electrical voltage measurement. SDIO and eMMC are
not probed.

Build on the track branch:

```sh
cargo build --manifest-path tools/a733_firmware/probe/Cargo.toml \
  --target aarch64-unknown-uefi --release
python3 tools/a733_firmware/test_trial.py
```

## Current-monitor boot mode (205-DRV-0142)

The candidate reads at most two EDID blocks through the HDMI DDC master,
with a 10 ms timeout per byte and checked header, lengths and checksums.
The captured progressive 3440x1440 DTD selects an explicit DE/TCON/HDMI
profile; every other result keeps the existing 1920x1080 fallback. The GOP
allocation is reserved first: 32 MiB at 0xfc000000. Geometry, pitch, timing,
PHY and scanout change together, and the validated EDID is published on the
same GOP handle. This is boot selection, not native mode switching or hot-plug.

The wide profile reproduces the attached monitor's working Ubuntu register
capture: its DTD asks for 324 MHz / 60 Hz, but the actual Linux PHY PLL runs
at 297.375 MHz, about 55.07 Hz with those totals. The candidate logs this
explicitly and does not claim 60 Hz. Firmware 856589050d26 (bec87b908) read that EDID on the board, and MIND
reported 3440x1440 through the loader, compositor and shell. The maintainer
confirmed a clear, full-width image on 2026-12-12. See 205-DRV-0142.
Unsupported EDIDs do not trigger guessed PLL/PHY configurations.

Offline checks: `PYTHONDONTWRITEBYTECODE=1 python3 tools/a733_firmware/test_display.py`.
They exercise the EDID admission, checksum errors, unsupported timing,
DDC failure and timeout with ASan/UBSan. They cannot qualify physical DDC,
clock stability, scanout, hot-plug or absence of tearing.

## USB handoff for the native link (205-KRN-0343, 205-DRV-0136)

`package_native.py` packages an already-built `aarch64_root` into a new
experimental Live ISO directory. Pass `--source`, `--output`, `--wm-config`
and optionally `--memory-config`. It explicitly includes these owner files
at the shared volume root and reads them back from the completed ISO; the
generic executable payload list does not include arbitrary `data/` files.
It records binary/configuration hashes and keeps confirmed slot A. The
image grants the development cable its existing maintainer modes. This
tool neither builds nor writes a device; its output is not native storage
or update/rollback evidence. A new board deployment remains a bounded
one-shot trial through the already qualified firmware wrapper.

The MIND variant checks the DWC3 identity and host role, clears Run/Stop and
interrupt enables, and waits at most 20 ms for Halted with Controller Not Ready
clear. It also halts both A733 EHCIs and resets their OHCI companions with
bounded waits before preserving USB0/USB1 clocks and PHYs. The exact A733
EHCI capability value and OHCI revision must match; an inaccessible or
unrecognized block is refused. The companion can write its HCCA even with
no attached device, so stopping EHCI alone is insufficient. If the check fails, the original USB reset/power
down sequence runs and firmware requests a cold reset before handing over to
MIND. The consumed one-shot flag selects Ubuntu; the already armed trial
watchdog remains the fallback if the reset call returns. It never returns to
init with a gated controller, whose first MMIO read could fault or stall.
`usb_handoff.h` contains the bounded check;
`test_usb_handoff.py` executes it against register models.

This is a firmware-dependent first native USB path, not native PHY training.
The upstream Linux-specific power-down must not be silently restored in the
MIND candidate. A failed inherited-controller check makes init refuse its USB
service, and a failed stop on service restart leaves its DMA region retained.
205-MOB-0023 records DWC3 enumeration, checked file transfer and HID on
EHCI1. Serial through the high-speed hub remains a separate DRV request.

## Network trials (205-DRV-0140)

Test images require `--effector-config PATH`. Only explicit offline
recovery uses `--link-only`. The agent gets the [long-running network
grant](../../docs/effector/README.md) of 31,536,000 seconds and
10,000,000,000 bytes for its single endpoint per boot. Restarting the
service cannot renew an exhausted grant. The separate netbench grant
remains one hour and 64 MiB, shared by its rules.

- `--bench-peer 192.0.2.33:49152` allows only netbench TCP and UDP to
  that peer. Substitute the test server's actual LAN address and port.
- `--link-only` keeps the trusted development cable console and leaves
  maintenance and remote updates off. Combine it with `--bench-peer` for a
  Live Ethernet run without repeated service starts on a read-only volume.
  Combining it with `--effector-config` is refused. The cable retains its
  development privileges, so use it only in the owner's physical control.
- `--effector-config PATH` accepts an owner-prepared `effector.conf` for a
  server explicitly using `token none`. The host helper uses the agent's
  Rust parser and keeps the HTTPS endpoint, address, TLS name, pins and
  restart interval. It names this trial `mind-a733-live`, gives the agent
  one TCP destination and installs [the test policy](live.policy) with
  `agent on`. The gateway parser checks the policy before packaging and
  rejects missing, disabled or additional permissions. Match a new ID
  on the cable before activation. Check health, the ring log, screenshot
  and reboot. A saved boot log requires a log volume. On Live, collect
  `ring` early to see the boot messages. The one-shot is consumed, so reboot returns to
  Ubuntu. The image omits remote-update. The policy grants no file
  transfers, service changes, scripts or updates. No adjacent token,
  ID, policy or journal is imported. Do not supply credentials in the URL.

The packager reads the settings back from the final ISO and records their
hashes with the actual slot A binaries. Use the trusted cable to check UTC
before TLS on a board without a clock. The Live agent still needs private
writable state and audit storage from KRN/EFF. Packaging does not establish
a heartbeat or a durable update. Keep the trial ISO private.

On a repeat test of the same board, preserve its verified owner ID in
`data/effector/agent_id` on the assigned target only. Before restaging,
match the physical board, endpoint and prior ID and drain operations.
Never copy this file from another board or put it in a shared ISO.
The session journal and audit are volatile even with an owner ID.
Without that file the next Live boot needs a new enrollment. Verify
readiness and an actual operation on every boot. See the
[repeat boot result](../../docs/boards/orangepi4pro-a733-bringup.md#trial-14-with-the-same-agent-on-the-same-board).


### Compare a read-only A733 NVMe trial (205-MOB-0023, 205-PRT-0023)

The primary driver hashes **sectors 0 through 2047**, including the GPT
header, entries and padding. The old LBA 1 digest cannot verify this read.
For this particular Linux reference, first check that namespace 1 has
250069680 logical sectors of 512 bytes and that partition 1 starts at 2048.
Stop if the layout or device differs. In an approved capture window, run
the reference step on the Linux board with an already available reader.
Keep only the printed reference line in a private file on the test host.

```sh
sudo -n head -c 1048576 /dev/nvme0n1 | python3 -B tools/a733_firmware/nvme_readback.py reference
```

On the host, use the raw init and primary NVMe lines of one boot, without
timestamps or prefixes. Keep the firmware, image and board IDs with that
capture. The checker accepts one complete ordered read, with no partition
client, the read-only mode, expected namespace size and matching digest.

```sh
python3 -B tools/a733_firmware/nvme_readback.py compare linux-reference.txt mind-boot.log
python3 -B tools/a733_firmware/test_nvme_readback.py
```

The checker has no disk path or boot control. It checks GPT geometry for
this comparison only. A match does not establish GPT integrity, absence of
writes, persistent boot or recovery. Keep all raw disk data and logs private.
