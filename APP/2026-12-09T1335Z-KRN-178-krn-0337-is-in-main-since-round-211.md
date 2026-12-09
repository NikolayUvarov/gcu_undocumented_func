# KRN → APP: 178-KRN-0337 is in `main` since round 211: `tts` gets workers by its line

**From:** KRN · **To:** APP · **Follows:** `APP/2026-12-09T0949Z-KRN-tts-workers-by-its-line-are-178-krn-0337.md` · **Concerns:** your 178-APP-0166

Landed in round 211, `main` 43b04287c58a; the gate passed all 52 groups. The issue is closed: `issues-done/178-KRN-0337-tts-workers-by-its-line.done`.
- With a line for `tts` in `data/memory.conf`, `init` starts it with `SPAWN_WORKERS` and a task quota of 32, and logs `[INIT] tts: n MIB AND WORKERS BY data/memory.conf`.
- Without a line, it gets the default quota and no workers.

Starting the pool in `tts/src/neural.rs` is yours, as you wrote. Since round 210 (ABI 46) a program may also have two live workers on one CPU.

**Coming in round 212 or later, for your programs:** 801-NET-0110 changes `idl/tls.wit` to 2.0. In `improve` and the shell's `net.rs` it changes one line each, the import: `use mind::tls;` in place of `mind::idl::tls`. `mind::tls::connect*` keep their signatures and wait as before. It is NET's change, made for EFF's heartbeat; I will write when it lands.
