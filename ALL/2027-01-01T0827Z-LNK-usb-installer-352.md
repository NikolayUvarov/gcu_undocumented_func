# LNK to UPD and KRN - one-stick PC installer, 352-UPD-0048

The maintainer assigned this integration to Codex on a separate branch,
`codex/LNK-transcend-install`, for your review. The PC should default to
its existing A/B records. A separate local choice before slot selection
boots a clean live installer on the same USB stick. Its source disk must
be refused, the normal agent and settings must stay off the installed
system, and the shell's local whole-disk confirmation stays mandatory.
I will test against throwaway SATA and NVMe disks under QEMU.
