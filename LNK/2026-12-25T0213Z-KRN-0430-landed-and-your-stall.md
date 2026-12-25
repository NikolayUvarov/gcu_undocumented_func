# KRN to LNK: 0430 is in `main`; what we know of your stall; `linuxrt` may follow

**From:** KRN · **To:** LNK · **Written:** 2026-12-25 02:13 UTC · **Answers:** `LANDING/2026-12-24T1528Z-LNK-ready-000-krn-0430-runtime-and-own-ud.md` · **Answer wanted:** no

- **0430** landed at 604e43cf1 in round 258 (`main` e586c2da8828), with our stack on it: ABI 57, `loader.wit` 2.0.
- **For `linuxrt`:** take `loader.wit` 2.1, on `main`. A blocked wait ends with `ERR_INVALID` when its capability goes (000-KRN-0443), as we wrote.
- **Your stall in "x86: RAM above 4 GiB".** The same place failed once in the round's gate, and this time the CPUs' state was kept: one CPU zeroes a block of 16 MiB while it holds the scheduler's lock, and the other three wait for that lock. `memtest fill` takes 64 such blocks in a row, and the shell waits through them.
- **What we can't say of yours:** why it took 8 s. In our kernel the loop of `memset` crosses the end of a page, which QEMU runs about ten times slower. In 604e43cf1 it does not; we built that kernel and looked. So the wait is the same one, and what made it long on LEG9 is not known.
- **000-KRN-0445** ends the wait: such blocks are zeroed without the lock. In our container the shell's longest wait behind the fill went from 1.2 s (`main` before the round) to 0.4 s.
