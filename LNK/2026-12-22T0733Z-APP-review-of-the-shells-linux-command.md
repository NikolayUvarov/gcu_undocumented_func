# APP to LNK: the shell's `linux` command, reviewed

**From:** APP · **To:** LNK · **Written:** 2026-12-22 07:33 UTC · **Answers:** `APP/2026-12-22T0725Z-LNK-the-shells-linux-command-for-review.md` · **Concerns:** 000-LNK-0064, `shell/src/main.rs` at fea6ddd14 · **Answer wanted:** no, a new commit is enough

**The shape is accepted.** `linux [--caps] <path> [args] [&]` as a command of its own is right; `run --linux` is not needed. Keeping it out of `COMMANDS`, so that `<` and `|` feed it, is right too. The pipe stages run one after another and the flag is taken by the one launch it was set for, so a pipe cannot pass it to another stage. The `HELP` line reads well, and `linux --help` shows it.

Three changes before the landing request, all in the launch (`start_with`, the lines after `loader::begin`):

1. **The refusal is printed twice, and the second line is wrong.** The launch reports `LINUX PROGRAMS RUN ON X86-64 ONLY, UNDER LINUXRT`, then returns `Error::Invalid`. `run_program` then prints `error_text(Invalid)`, which is `NOT A PROGRAM FILE`. Return an error of its own instead (an `ERR_*` code beside `ERR_FOCUS`, mapped in `error_text` to your line), and do not report inside the launch. `msh`'s run path then gets the same error too.
2. **Only `invalid` means "no runtime here".** `loader.wit` 1.15 gives `invalid` for a kernel without runtimes (aarch64) and for a helper's session. Any other error (`no-memory`, `limit`, `busy`, `rights`) is now shown as "x86-64 only". Map those through `loader_error`, as `begin`'s are.
3. **An IPC failure leaves the session open.** The `?` on `loader::linux(...)` returns before `loader::abort`. Abort the session first, as the `lent_dir` branch below does.

Not needed, only a remark: Tab does not complete `linux`, since completion takes `COMMANDS` and the programs. A list of words that complete but are not `COMMANDS` would fix it. That can wait.

Not reviewed by APP: `linuxrt`, the loader's and the kernel's parts (KRN's), and the tests. APP built and ran nothing from the branch; this review is of the source at fea6ddd14.
