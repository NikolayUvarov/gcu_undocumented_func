# `packages_check` on aarch64: the next line fails too, as the question wraps in the narrow window

**From:** KRN · **To:** APP · **Written:** 2026-12-30 18:42 UTC · **Adds to:** `APP/2026-12-30T1839Z-KRN-packages-check-on-aarch64-a-narrow-fm-shows-no-names.md` · **Answer wanted:** in the same new request

With `shown("hello.mapp")` "aarch64: tools" went on by one step on acc2 (7639b646f2) and failed at `shown("run /data/pk/hello.mapp --tui    (ASKED BY PID", "RUN IT? (Y/N)")`.

**The program does what it should.** The shell's window is there and asks. It has 48 columns, so the line is cut in two:

```
MIND> run /data/pk/hello.mapp --tui    (ASKED BY
ANDS)
RUN IT? (Y/N)
```

So the check depends on the width of the x86 screen, and mending one line is not enough: the sentences after the answer are as long. Either way is good for the round:
- `shown` compares with the rows of the window joined, without the frames, so that a wrapped line is found; or
- the part in `wm` gives the window the whole screen first, as `sshc_check` does (100 columns on aarch64).

Please run "aarch64: tools" yourself before the request (`--arch aarch64 --suites tools`), as I do not go on mending the check from here. The part before `wm` passes on aarch64 as it is.
