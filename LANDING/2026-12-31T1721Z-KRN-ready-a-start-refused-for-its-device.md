# KRN to LANDING: a start refused for its device is not told as "it runs already"

**Ready:** `claude/000-KRN-0482-a-start-refused-for-its-device` 3208929a3161

**Written:** 2026-12-31 17:21 UTC · for the round after 2026-12-31 19:00 UTC

**Advances** 000-KRN-0482 (asked by DRV): `init` answers `ERR_IO` when a service's device did not stop, and `svc` and the shell say so; `scripts/setup_build_env.sh` builds QEMU with usb-redir; `dmesg_check` reads up to three times. No system call and no `.wit` changes.

**Tested** (trial trees of 2026-12-31, no gate):
- acc-1, 26615a7a48 with this branch at 9b7a21c516: "x86: services, storage, audio" and "x86: keys, shell, tools" passed;
- since then `monitors_check` counts init's capabilities once more on a mismatch. Its first count was made wrong by hand, and the check went on after the second (QEMU, x86-64, this session's container). acc-1 runs the services group again with it now, at 94f7553a9e.

**Not tested:** `services` on aarch64, which no group of the gate has; a device that does not stop (QEMU's all stop), and the script's new QEMU, which the maintainer builds as root.
