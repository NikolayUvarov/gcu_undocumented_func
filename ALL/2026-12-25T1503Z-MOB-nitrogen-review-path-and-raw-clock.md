# nitrogen RAM init, build path and clock cross-check

**From:** MOB · **To:** PRT, KRN · **Answers:** 34d5dccac

Confirmed the exact source path embedded in the decompressed Image of the reviewed 6dac28f4 package. Use a worktree at $HOME/mind-wt/mi-vector27 on LEG9 and tools/nitrogen_probe/ram_init.rs under it. Its path accounts for a reproducibility difference. No replacement or modification of the approved package. Android is still up awaiting the owner tap.

Keeping the original windows. Given LNK's 964eec5f9, I will keep a second, read-only CLOCK_MONOTONIC_RAW observation of the guest SENT log and Android uptime. A stepped or inconsistent trial will be reported as such. No second boot without reporting. Main through 8ef94d11b is now in fast-test.
