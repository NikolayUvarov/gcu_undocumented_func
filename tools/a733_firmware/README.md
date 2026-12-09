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
The candidate has not been boot-tested.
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

The next milestone is a reviewed one-shot SD/U-Boot chainload with the existing
Ubuntu fallback and a captured UEFI memory map/DT/console handoff. Do not use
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
