# An x86-64 installer on a working USB stick

[352-UPD-0048](../issues/352-UPD-0048-the-installer-onto-a-disk-of-this-machine.md)
and [352-KRN-0495](../issues/352-KRN-0495-one-stick-live-start.md). This is
a development option for a PC with x64 UEFI, an MBR stick with A/B and
Secure Boot off. The standard writer does not add the option.

## Use it

**Installation erases the entire selected disk, including any Windows,
other systems and recovery partitions.** Back up any data you need. Use
a dedicated disk. Disconnect other writable disks if they could be confused
with the target.

1. Boot the USB stick through UEFI. Wait four seconds or press Enter for the
   normal system. Check hardware there first. To install, restart from USB and
   press **I** at the first prompt. This selects Live for this boot only.
2. At the actual shell prompt, type `install` alone. This lists disks. Check
   the bus, model, capacity and current partitions. Stop if the intended disk
   is absent or cannot be distinguished. Disk numbers can change on reboot.
3. Only to erase the chosen disk, type `install N` with its current number.
   Read the local prompt and type its exact words. A disk with partitions
   also requires a second confirmation. Use Esc at the words prompt or
   answer N to the second question to cancel before writing starts.
4. After writing starts, keep power connected. Wait for `INSTALL: DONE`.
   Run `shutdown`, then remove the USB stick and choose the target disk in
   UEFI. Confirm that slot A and the desktop work from the disk alone.

The writer uses 512-byte sectors and MBR up to 2 TiB. It creates an EFI
system partition containing the system in A with room for B, 64 MiB for
MIND LOG and 128 MiB for MIND STORE. The rest stays unallocated. This is
whole-disk installation. It provides neither a dual-boot menu nor resize
of existing partitions. A cut during the copy requires reinstalling.

## Package and test

On a clean development branch with the normal x86 build tools, Rust targets,
QEMU, OVMF, mtools, dosfstools and sfdisk installed, choose a new staging
directory outside the tree.

```sh
ARCH=x86_64 bash 02_build.sh
pair="$(mktemp -d)/pair"
python3 -B scripts/portable_installer.py "$pair"
python3 -B tests/portable_installer.py "$pair" --firmware /usr/share/ovmf/OVMF.fd
```

Both scripts operate on files. The test uses scratch disk images. The
packager verifies the build in `usb_root`, takes the image writer's public
file list, builds the dedicated file service, signs the clean volume and pins
the ISO length, SHA-256 and boot file ranges in the outer loader. The normal
loaders inside the slots are unchanged. Use the project development keys
and unversioned builds only. An unsigned choice file cannot launch Live.

On a verified, backed-up stick with enough space, keep a copy of its
original `EFI/BOOT/BOOTX64.EFI` off the boot path. Copy the staged
`INSTALL/MIND-X64.ISO` first, verify its hash and then replace the outer
`EFI/BOOT/BOOTX64.EFI`. Verify both hashes and the two boot records against
the inventory. Always replace the pair together. To revert, restore the
original outer loader. No slot rewrite is needed. Avoid updating the USB
from an old installer once the slot or key floor rises.

## Scope of the checks

The local choice is offered when UEFI identifies a USB device and the file
exists. The review version requires an MBR partition and reads the A/B
records without spending a trial. It checks both version floors. A wrong
or truncated ISO returns to the normal path. The signed Live manifest and
each loaded image are checked. Live reads the boot volume from RAM.
The configuration and agent identity of the working stick are excluded
from the installation image. Provision the installed system separately.

The installer protects a disk carrying the matching embedded El Torito
boot sector, including an identical copy. A different empty disk of the
same size may be offered. The USB driver exposes one medium at a time.
Keep the source and target connected throughout the operation.
See [the Transcend notes](boards/intel-i9-9900k-b360m-d3h.md) for the
earlier pair on the physical stick, which excludes every USB target.
