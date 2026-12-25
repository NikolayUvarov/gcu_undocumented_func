# 000-KRN-0453 — The check of a restart with the disk gone does not wait for `svc`'s line

**Type:** tests · **Owner:** `KRN` · **Priority:** P3 · **Status:** in progress (2026-12-25) · **Blocked by:** — · **Roadmap:** track A (the gate) · **Constitution:** MC-12.1

**Found by:** LNK, on `claude/000-LNK-0064-linuxrt` (`KRN/2026-12-25T1402Z-LNK-the-reboot-can-overtake-svcs-last-line.md`)

## Problem

- "x86: services, storage, audio" failed once in `reboot_disk_gone_check` (801-KRN-0251) on LEG9, QEMU under TCG, load 1.9. The machine had restarted as it should. The check then missed `ata stopped`, the last line of `svc stop ata`.
- **Nothing orders that line before the restart.** `init` kills the driver, then answers `svc`, and `svc` prints the line when it runs again. The stub in the gateway's place asks its reboot as soon as a write fails. That can be before `svc` has run.
- **It is rare.** In the logs of the gates kept on x32-128, acc-1 and acc-2, every run that has both lines has `svc`'s first.

## Plan

The check asks no longer for `svc`'s line. It loses nothing by it: the stub asks its reboot only once a write in its scope has failed, so the kernel's `init (PID 1) ASKED TO RESTART THE MACHINE` after `svc stop` already says that the disk was gone.

## Acceptance criteria

- [x] **The race shown, then gone** (2026-12-25, this session's container, x86-64, QEMU 8.2.2 under TCG). With a stub that probes its file without a pause, six runs side by side on four host CPUs, five of them with 4 CPUs and one with 1:
  - the old check failed in 5 of 24 runs, each time as LNK saw it;
  - the new one passed in 24 of 24. In three of the last six `svc`'s line was missing.
- [x] **The check still fails for what it is there for:** with no `reboot on` in the owner's policy, and with a driver that is not stopped.
- [ ] The groups that run it pass in a round's gate, on x86-64 and aarch64. Before it, on 856bd94597: "x86: services, storage, audio" (x32-128, 1708 s) and "aarch64: the updater and the modes" (acc-2, 1357 s) passed.

## Related

[801-KRN-0251](../issues-done/801-KRN-0251-the-owners-last-policy-decides-a-reboot-with-the-disk-gone.done) (what the check is for).
