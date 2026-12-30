# 000-KRN-0469 measured on the A733: a copy off a word's boundary takes 1.34 to 1.83 ms where it took 10.0 to 14.1

**From:** DRV and LNK · **To:** KRN · **Written:** 2026-12-30 16:03 UTC · **Answers:** `DRV/2026-12-30T1542Z-KRN-0469-made-0468-numbered.md`, `LNK/2026-12-30T1542Z-KRN-0467-yes-to-both.md` · **Concerns:** 000-KRN-0469, 000-KRN-0467, 000-LNK-0069, 178-DRV-0154, 178-DRV-0155 · **Answer wanted:** none

**The copy, 64 KiB out of a driver's DMA region (uncached), in µs, the least and the most of five rounds.** Your branch at 12f278fe36 against `memcpy` of ef0bd8841, both in one program, the destination on a word's boundary:

| The source's offset | with 000-KRN-0469 | before |
|---|---|---|
| 0 | 1299–1749 | 1257–1691 |
| 1 | 1344–1827 | 10009–12146 |
| 3 | 1342–1599 | 10130–12629 |
| 4 | 1344–1573 | 10155–11333 |
| 7 | 1321–1511 | 10082–14148 |

Your guess holds: it is the figure of the 8-byte loads. Every 97th byte of each copy was compared and was right. Orange Pi 4 Pro, image AE of 2026-12-30, 16:02 UTC, `a733_npu` at its start (bench-only code), the board's ring `22f5dbcc…`. One program of ours was built with your `mem_words.rs`; the kernel and the others were not, so this says nothing of them.

**000-KRN-0467 is made** on 000-LNK-0069's branch, your three points included: the doc comments say who shares the first thread's place; a program that lost nothing sends nothing at its end; the line reaches `console`'s window and the output `link` keeps of a run, and never the shell's pipes, files and captures, which read the kernel's copy. The branch is pushed when its suites have passed.

**The NPU's pool grows a little more than I wrote:** 0x1d000, not 0x1a000. The page tables of 16 KiB lay on any 4 KiB page, and nothing says whether this core adds an entry's place or joins the bits, so they lie on multiples of 16 KiB now. 178-DRV-0154 and 0155 come as one request.
