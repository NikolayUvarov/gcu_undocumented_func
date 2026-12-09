# 000-DRV-0135 — `virtio_input` names its device up to the first NUL

**Type:** driver (`virtio_input`) · **Owner:** `DRV` · **Priority:** P3 · **Status:** open (2026-12-09: the fix and its host case on `claude/000-DRV-0135-virtio-input-name-at-nul`) · **Blocked by:** — · **Roadmap:** A · **Constitution:** MC-12.1

## Problem

`virtio_input` reads the device's `ID_NAME` for the length the device gives, and QEMU counts the terminating NUL in it. So the driver keeps and prints the NUL: `[VIRTIO_INPUT] QEMU Virtio Keyboard\0 KEYBOARD QUEUE=64 MSI-X`, and the same for the tablet.

On aarch64's `virt` that NUL reached the system log saved on `log:`. `grep` then took the file for binary, and the aarch64 USB image's log check failed. KRN found it, and `logd` now drops a NUL from a record (000-KRN-0336), so the log is safe either way. But the name is also used beyond the log. KRN's request is `DRV/2026-12-09T1148Z-KRN-virtio-input-names-its-device-with-a-nul-request-for-000-krn-0336.md` on `internal-dev-messages`, recorded in `issues/requests-DRV.md` on KRN's branch.

## Plan

Cut the name at its first NUL before it is kept or printed. The rule is `events::name_len`, free of `mind`, so `tests/virtio_input_host.rs` checks it.

## Acceptance criteria

- [x] `events::name_len` gives the length up to the first NUL, or the whole length without one; `tests/virtio_input_host.rs`'s `a_name_ends_at_its_first_nul` passes (LEG9, 2026-12-09).
- [ ] In QEMU, `virtio_input`'s lines show `QEMU Virtio Keyboard KEYBOARD …` and `QEMU Virtio Tablet …` with no control character (the x86 groups' logs). The tablet's line is shown (Progress); the keyboard's is not in the logs kept by that group.

## Progress

**2026-12-09, LEG9 (WSL2), at 884cb02d0:** `scripts/ci_local.sh` "build (x86)", "build (x86 test programs)", "host tests" and "x86: keys, shell, tools" passed. That group's log holds `[VIRTIO_INPUT] QEMU Virtio Tablet X=0..32767 Y=0..32767 QUEUE=64 MSI-X`, with no NUL or other control character before ` X=` (read with `cat -A`). This is QEMU's evidence only (MC-12.9).

## Related

- 000-KRN-0336: `logd` keeps a record to one line of text.
- [161](../issues-done/161-absolute-pointer-virtio-tablet.done): the driver's tablet, where the name is first read.
