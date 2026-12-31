# OpenSSH as a client of our server, and what its terminal expects

What was met while `sshd`'s console became a terminal and took the old SCP protocol (265-NET-0113, 0114, 0115, 2026-12-30). Seen with OpenSSH 9.6p1 (`Ubuntu-3ubuntu13.20`) as the client, against the `ssh` crate's server on the host and in QEMU x86-64, unless a line says otherwise.

## The terminal

- **One read of the terminal is one channel message.** An arrow's `ESC [ D` came whole in every run. So an ESC that ends its message can be taken for the Esc key, with no timer. A client that cut its messages elsewhere would lose this.
- **A full row keeps the cursor in its last cell** until the next character, which then goes to the next row. VT100 and xterm do so, and our own emulator (`libmind/src/vt.rs`, the field `wrap`). A line editor that counts cells must take the cursor on by itself: a space and CR do it. Without them the editor's test (`ssh/tests/line.rs`) fails at once, its terminal made after the same rule.
- **A wide character that does not fit the last cell** leaves it as it was. The editor writes a space there first.
- **`window-change`** comes for a `SIGWINCH` of the client. The terminal may have wrapped its text anew by then, in its own way, so the editor only takes the new width: Ctrl+L draws the line right again.

## The old SCP protocol (`scp -O`)

- **`scp` uses SFTP by default from OpenSSH 9.0.** 8.9, Ubuntu 22.04's, uses the old protocol unless given `-s`; `-O` and `-s` exist from 8.7 (OpenSSH's release notes).
- **The remote path is one string for a shell.** The client sends `scp -f PATH` as typed.
- **Fetching, the client checks the name it is sent** against what it asked for, by a shell pattern with backslashes. Quotes are not understood there: `scp -O 'host:"my file"' .` ends with `protocol error: filename does not match request`, though the server took the quotes off and sent the right file. `my\ file` works. Sending a file has no such check.
- **An error is a line that starts with byte 1**; the client prints it and goes on. The exit status of the session decides `scp`'s own.

## Sessions

- **The reason of an `SSH_MSG_DISCONNECT` is shown** even with `LogLevel=ERROR`: `Received disconnect from … : three sessions of this key are open`.
- **Three `ssh` started together** open their connections before the first has logged in. A server that refuses connections past two that have yet to log in makes the third fail. Leaving it in the listener's queue costs it a second.
- **`ControlMaster`** puts each later session into the first connection as a channel. A server with one channel a connection breaks it.
- **OpenSSH obeys the window it is given,** 512 KiB as well as 2 MiB: 20 000 000 bytes went up whole over two channels at once, beside a console.
