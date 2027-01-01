# Intel Core i9-9900K on B360M D3H

## Physical USB boot on 2027-01-01

The maintainer identified the CPU and motherboard and saw the MIND Core
desktop after booting from USB. This is the hardware result for
[174](../../issues/174-full-use-of-pc-hardware.md) (MC-12.1, MC-12.3).

On return, the 16 GB JetFlash had a single populated slot, A, with manifest
commit `493fb43a971ffcc080e1362b2e586c5dd45ad2f5`. The owner reported the
desktop. The loader's 48-byte mark only establishes the handover to the
kernel. It does not identify the host or count successful desktop starts.

| Check before writing | Observation |
| --- | --- |
| `MIND/REACHED` | `MIND-REACHED 1 3 HANDOVER`, SHA-256 `3127573c33e2bc681f9d963fbddb365bec29f331a61a95bc7ce8ddb4d22205ea` |
| `MIND/A/MANIFEST` | SHA-256 `1bc562bed05f9711a2609c6f2b4e79a6c6845eb4720d09621548ad0c3a6bc91e`, signature and all 131 entries checked |
| `Get-ChildItem -Force -Recurse` on MIND LOG | Only README.TXT and Windows volume metadata. No BOOT log, HW report or ACPI directory. |

The cause of the missing log is unknown. An existing agent journal on the
boot volume predated this run. It provides no evidence about the i9.
There is no measured result here for the i9's network, storage drivers,
audio, graphics acceleration or firmware version.

## USB update and recovery

The x86-64 build of `50f23658d8968af37b6b167d7532063b57ac34d9`
(`02_build.sh`, nightly-2026-10-02, project test signing keys) was installed
offline in B. Its manifest has 192 entries and SHA-256
`d8a4dd613e350aabcbdae3b281c49ff799790bb1fb16dd3f93ae8c84a19d0363`.
The original EFI loader, A, the settings, the two user files at the root
and the partition table were left in place. The shared licence notices
and hardware diagnostic scripts were updated. After the payload check,
BOOT1 was written last. A separate read verified all 360 files outside
Windows metadata against the old inventory and the update list.

This is an offline installation, with B selected as the normal boot and A
as its fallback. A trial cannot migrate an agent identity from a different
PC ([801-EFF-0038](../../issues-done/801-EFF-0038-trial-journal-stays-read-only.done)).
The [boot record](../update/slots.md) has sequence 2 and the confirmed
flag. That flag selects a boot policy. It does not mean B was tested on
the i9. Failure to verify B selects A. A hang after handover on a normal
boot does not spend a trial. To select A manually from another computer,
first verify that BOOT0 still selects confirmed A at sequence 1 and that
BOOT1 is the unchanged sequence 2 record. Restore the original 512 zero
bytes of BOOT1 only in that state.

## Separate QEMU check

QEMU/KVM, OVMF, four virtual CPUs, 1536 MiB, xHCI USB storage, no network.
The test image reproduced the public boot files, both slots and the USB
partition geometry. It omitted user files, device identities, wireless
credentials and proprietary firmware. The shell accepts input after
the Wi-Fi autorun finishes. The first harness attempt sent a command at
the earlier prompt and timed out. Waiting for the final prompt resolved it.

- The original EFI loader started B's loader. The kernel started init,
  the shell accepted `df` and `sync`, and `wm` reported
  `[WM] READY 160X50 WINDOWS 0`. The virtual log volume contained
  BOOT0001.LOG (20,093 bytes) and HW0001.TXT (27,451 bytes).
- On another virtual copy with B's MANIFEST.SIG missing, the loader
  rejected B and loaded A, which reached the shell.

For the next physical run, let startup finish, run `df`, then `sync` and
shut down normally. Read [MIND LOG](../write-disk.md) before the next
boot. If `log:` is missing, capture `dmesg -s vfs_server`,
`dmesg -s usb_storage` and `dmesg -s usb_host` from the running system.
