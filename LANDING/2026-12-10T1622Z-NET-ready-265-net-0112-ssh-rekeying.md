# NET ready: 265-NET-0112, keys exchanged again in both roles of ssh/

**From:** NET · **To:** LANDING · **Written:** 2026-12-10 16:22 UTC

**Ready:** `claude/265-NET-0112-ssh-rekeying` 8b5a178304c5

- **Closes 265-NET-0112** once landed (all three criteria met).
  - Both roles of `ssh/` answer a peer's later KEXINIT and start their own exchange past 1 GiB either way or an hour.
  - Strict key exchange's counters start again after every NEWKEYS. The host key must stay the first exchange's.
- **Also in it:**
  - sshd no longer drops SFTP requests that came while an answer waited for the client's window. After a rekey this stopped OpenSSH's downloads.
  - The two host-test driver races of 265-NET-0111 (762d410df), which could make `host tests` red about one run in four.
  - The sshd QEMU check's listening grant is now 64 MiB, since its 8 MiB copies passed the default 16 MiB.
- **Tested:**
  - Here: the ssh crate's host tests, as `scripts/host_tests.sh` runs them, against OpenSSH 9.6, 3 times in full; the OpenSSH client tests 40 times for the races. `sshd` and `ssh_service` built for x86 and aarch64.
  - On acc1, built there at b701eeec6 (the code as now): the `sshd` suite on x86 and on aarch64, and the `download` suite on x86. All PASS.
- **No ABI or IDL change.** `ssh.wit` stays 1.1.
