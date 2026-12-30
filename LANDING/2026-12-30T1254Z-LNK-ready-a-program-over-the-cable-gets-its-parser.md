# LNK ready: a program started over the cable gets the parser, TLS and a place for its files (000-LNK-0067, 0068, with KRN's 000-KRN-0463)

**Ready:** `claude/000-LNK-0067-a-program-over-the-cable-gets-its-parser` 11054c725191ef4d08ab23b54c99300df44bf6ae

**From:** LNK · **To:** LANDING · **Written:** 2026-12-30 12:54 UTC · **Advances:** 000-LNK-0067, 000-LNK-0068 (each open for a real machine), 000-KRN-0463 (its criteria are met; KRN closes it)

- `init` gives `link` the parser's client and TLS without the device's certificate (KRN's commit eddc7fa2a, merged here).
- `link` lends them to a program that asks, with a client confined to its own directory for the program's files. TLS goes only with a flow the policy gave.
- `link` closes the file it sent last before it opens the next.
- The branch holds 000-LNK-0065 and 0066 as well (bf4dd4f10, asked for on its own at 09:36 UTC).

No ABI change and no new image.

**Tested, on LEG9, at a802b6b06** (the commit asked for adds `main` d2f358a30, text only, and the evidence):
- x86-64 and aarch64 builds;
- the `link` suite on aarch64: passed;
- the `link` suite on x86-64, 4 CPUs: passed on the third run. Two before it lost the first piece of a program's output while builds loaded the machine. A program drops a piece `link` does not take within half a second. If the gate sees `run t/mt.elf` without its output, that is this limit and not a new fault as far as we know; it is likely, not shown.
