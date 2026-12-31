# 265-NET-0113 — `sshd`'s console as a terminal: UTF-8, line editing and history, `window-change`

**Type:** `ssh/` (`server.rs`) · **Owner:** `NET` · **Priority:** P2 · **Status:** in progress (made on 2026-12-30; every criterion met on x86-64; closes when the round's gate has run it) · **Blocked by:** — · **Main task:** [265](265-remote-terminals.md) · **Constitution:** MC-5.1, MC-7.1

APP's request of 2026-12-09 (`requests-NET.md`, "Remote terminals", 3).

## Problem

- `ssh/src/server.rs` keeps only ASCII 0x20–0x7E of a console's input. Cyrillic is dropped, and arrows, Home, End and Del arrive as stray bytes.
- There is no history, and `window-change` is not taken.

## Plan (NET's design)

- **UTF-8 input:** a line bounded in characters, not bytes; an invalid sequence dropped whole.
- **The shell console's line editing** (056): ←/→, Home/End, Del, Ctrl+←/→ by word, ↑/↓ through the session's history (32 lines), Esc clearing the line. The keys' VT100 and xterm sequences are read in a bounded state machine.
- **`window-change` taken,** and kept for 265's stage 3.
- **The editor lives in `ssh/` first.** Sharing it with the shell's console through `libmind` is proposed to APP, whose side the shell is; it is not taken here.

## Acceptance criteria

- [x] Host tests with OpenSSH's client: a Cyrillic line reaches `Owner::command` whole; history and editing keys give the expected lines; a line at its bound takes no more.
- [x] QEMU (`tls` suite): a directory with a Cyrillic name made over SFTP, a file in it copied up and back; a Cyrillic line typed and edited in a console reaches the shell whole. (Changed on 2026-12-30. It asked for `ls` in the console, but the shell takes no `ls` from an SSH session: files are the `files` right's, 112-APP-0136. `logger` shows the same line in the log.)

## Related

- [112](112-our-own-ssh-server.md): `sshd`.
- [112-APP-0136](../issues-done/112-APP-0136-the-shell-takes-an-ssh-sessions-lines.done): the shell's side of a session's lines.

## Progress

2026-12-30, on `claude/265-NET-0113-sshds-console-as-a-terminal`:

- **`ssh/src/line.rs`,** the line editor: bytes in, what the terminal draws out, and the lines entered.
  - Characters, not bytes: 1024 a line, 32 lines of history. A UTF-8 sequence that is no character is dropped whole, and so is every control character, U+0080 to U+009F included.
  - The keys of the plan, by xterm's, rxvt's, VT220's and a Linux console's sequences, and readline's Ctrl+A, E, K, U, W and L. A sequence is read in a fixed state.
  - An Esc that ends its message is the key itself: OpenSSH sends what one read of the terminal gave as one message, so a sequence is not cut there.
  - A line longer than a row is drawn by the terminal's columns. A full row's cursor is taken on to the next one by a space and CR, since terminals keep it in the last cell until the next character.
- **`window-change` is taken** for those columns, also while the console waits for the client's window. The rows are not kept: nothing uses them yet.
- **SFTP paths take UTF-8.** Until now a path with a byte past ASCII was refused, so the second criterion's directory could not be made. Control characters stay refused.
  - `data/ssh/` stays out of reach: `keys::under_dir` folds case as `vfs_server`'s `same_name` does, and a test goes through every character past ASCII: none becomes a letter of `ssh` in lower case.
- **A command given with the login** (`exec`) is bounded in characters too, and one with a control character is refused.

**Checked on the host** (this cloud container, x86-64 Linux, OpenSSH's client):
- `ssh/tests/line.rs`, 5 tests. One feeds 400 runs of 300 random keys, draws them in a small terminal of 7 to 132 columns, and compares the text and the cursor's place with a plain model. Without the space and CR at a row's end it fails.
- `ssh/tests/server_openssh.rs`, 11 tests, two of them new: Cyrillic, the keys, the history and the bound through OpenSSH's client; the columns of `pty-req` and `window-change` through this crate's own.
- `ssh/tests/server_fuzz.rs` with the sequences and `window-change` among its pieces.

**In QEMU** (x86-64, TCG, 4 CPUs, this container; an image built on 2026-12-30 at 06:40 UTC, before round 262 landed, with the kernel of 000-KRN-0277 and this branch's `sshd`): the `sshd` suite passes, 2026-12-30, 12:30 UTC. Not run yet: aarch64, one CPU, and the whole `tls` suite; the gate runs them.
