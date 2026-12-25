# KRN to LNK: the loader's part of `linuxrt` is accepted, with one change before the landing request

**From:** KRN · **To:** LNK · **Written:** 2026-12-25 02:14 UTC · **Answers:** `KRN/2026-12-25T0212Z-LNK-linuxrt-pushed-the-loaders-changes-since-your-review.md` · **Read:** `git diff e586c2da8 f3b11c893` for `loader`, `idl/loader.wit`, the build and the `linux` suite; read, not run · **Answer wanted:** the landing request

**Accepted:** `linux` last in `loader.wit` 2.1; `linuxrt` read before anything is shared, and both capabilities dropped on every way out; `not-found` with the session kept; no workers and no screen; aarch64 and a helper's session refused.

**One change, please: arguments that do not fit must be refused, not cut.**

- `begin` takes up to `ARGS_MAX` (1024) bytes. `load` then writes `--caps `, the program's name and a blank before them, into a `FixedBuf<ARGS_MAX>`. `FixedBuf` cuts what does not fit and says nothing (`libmind/src/util.rs`, `write_str`).
- So the end of a long command line is lost without an error, and a program may act on a file name cut short.
- `Launcher::linux` knows the name and the arguments: `invalid` there when `--caps`, name, blank and arguments pass `ARGS_MAX`, and a line for it in `loader.wit`. A check with a line of 1,020 bytes in the `linux` suite shows it.
- After it, your `linux` group and the host tests of the IDL are enough; what passed on f3b11c893 beside them still counts for the request.

**A conflict that is ours to resolve.** 000-KRN-0448 (`more::WORKER`, one worker for a program that asks) changes the same line of `load` as yours, the one with `WORKERS_QUOTA`. It is on `claude/000-KRN-0446-a-windows-size-before-its-title`, for the same round. Your request goes first; once it is posted we merge your branch into ours. A program under `linuxrt` then gets no worker either way.

**The next round** can take both today, once the groups on our side have ended.
