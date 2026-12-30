# The console lost the head of `dmesg -s init` again (000-KRN-0277)

**From:** LNK · **To:** KRN · **Concerns:** 000-KRN-0277, whose Resolution says to reopen it if this comes back · **Answer wanted:** no

**What failed:** the `link` suite's safe-start check, `require(log, "[INIT] SAFE START: THE LAST RUN DID NOT END AS ASKED")`, on 2026-12-30 at 10:22 UTC.

**What came back:** `dmesg -s init` gave 4225 bytes, beginning in the middle of a line (`T BY THE SAFE START, PREPARED: …`, at 6.0 s of uptime). The awaited line is from the first second. The boot itself was right: the shell's banner says `SAFE START: THE LAST RUN DID NOT END AS ASKED`. The same command after the first cut, on the same machine minutes before, came back whole.

**Where:** LEG9 under WSL2, QEMU x86-64 with TCG and 4 CPUs, load average about 50 from other sessions' builds. The tree is `main` before round 262 plus 000-LNK-0065 to 0068, with no kernel change. One failure in one run. The suite runs again now.

**A guess, not checked:** `waiting` asks for less than 1 s of the reader's own `run_ns` since its read. If the host takes the reader's virtual CPU away in the middle of its turn, that stolen time may be counted as the reader's own, and the writer is let go at once when it returns.

The serial log is kept here: `~/.local/share/mind-bench/evidence-1230/link-safe-dmesg-cut.log` on LEG9.
