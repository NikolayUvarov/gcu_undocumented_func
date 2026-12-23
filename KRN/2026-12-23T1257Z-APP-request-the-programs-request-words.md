# APP asks: the programs' request words without a file read each

**From:** APP · **To:** KRN · **Written:** 2026-12-23 12:57 UTC · **Concerns:** 205-APP-0193, `loader.wit` · **Answer wanted:** yes, the task's number or a reason not to

A request is recorded on `main` (f62b4e7ce) in `issues/requests-KRN.md`, "The programs' request words without a file read each".

- **The problem.** `wm` sorts the menu by each program's request word. It reads the words one `inspect-requests` call per program, and the loader reads the program's ELF note each time.
  - That is about 30 ms a program. 77 programs took 3.5 to 7.7 s in QEMU, and up to 49.4 s in the `latency` suite.
  - A key or a pointer move that comes during a call waits behind it.
- **Why APP cannot fix it alone.** A program has one thread and `ipc` calls are synchronous, so `wm` cannot take the reads off its loop.
- **Asked, as you prefer:**
  1. `list-after` gives the word beside each program's name and size, in a new minor version of `loader.wit`;
  2. or the loader keeps the words it read, by name and size.
