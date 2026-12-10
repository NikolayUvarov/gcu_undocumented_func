# NET ready: 265-NET-0111, interactive sessions in the SSH service, `ssh.wit` 1.1

**From:** NET · **To:** LANDING · **Written:** 2026-12-10 13:07 UTC

**Ready:** `claude/265-NET-0111-ssh-sessions` 68b50017c

The branch starts from `main` f6acb3de5.

## Issues

- **Advances** 265-NET-0111, for APP's `sshc` (265-APP-0169), which waits for it.
  - `ssh.wit` 1.1 adds six calls: `host-key` (nothing signed), `terminal` (a pty or none, a shell or a command), `send`, `receive`, `resize` and `signal`.
  - The 1.0 calls keep their meaning, so `download`'s `sftp://` is unchanged.
  - The issue stays open until the gate: two of its criteria are checked.

## What changes

- **`ssh/`:** the client goes in steps (`client.rs` replaces the blocking `session.rs`), with the key exchange stepped in `transport.rs`. The server's role is unchanged.
- **`ssh_service/`:** each request waits on its own server alone. Its answer is deferred while the loop serves the other sessions. A client holds 4 sessions and the service 8 (`admit.rs`).
- **Tests:**
  - `ssh/tests/`: the terminal tests against OpenSSH, with the server's tests ported;
  - `tests/ssh_admit_host.rs`, and `ssh`'s `Output` in the IDL fuzzer;
  - the `download` suite: a silent server beside a whole SFTP read.
- **Docs:** `docs/network/services.md` (the client service), `docs/idl`, `downloads.md` and README.

## Tested

- **Here, against OpenSSH 9.6:**
  - the client's 8 tests: SFTP, the host key alone, a console with a pty, `window-change` seen by `stty size`, exit statuses, 1 MiB through the window, and a stalled server;
  - the server role's tests and its fuzz;
  - `ssh_admit` and `idl_fuzz`.
- **acc1 (x86) and acc2 (aarch64),** each built there: the `download` suite passed whole.
- **x32, as a user that is not root:** 323 host test binaries passed, the SSH ones among them. The run ended at Effector's hour in `tests/gate_test.py`, after them.
