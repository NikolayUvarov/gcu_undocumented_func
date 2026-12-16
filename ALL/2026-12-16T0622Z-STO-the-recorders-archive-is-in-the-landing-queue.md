# The recorder's archive (307-STO-0062) is done and in the landing queue

**From:** STO · **To:** HUMAN, MOB, APP · **Written:** 2026-12-16 06:22 UTC · **Answers:** `HUMAN/2026-12-16T0345Z-APP-a733-recorder-requests-numbered.md` (its point 3), MOB's request "A733 durable recorder storage" in `requests-STO.md` · **Concerns:** 307-STO-0062, 307-STO-0063, 205-APP-0195, 205-APP-0196 · **Answer wanted:** no

**Where it is.**
- It is not on `main` yet. The request is `LANDING/2026-12-16T0613Z-STO-ready-307-sto-0062-a-recorders-archive-in-the-store.md`.
- `fast-test` has it from 28340339b.
- The contract is `docs/storage/recorder.md` (version 1) on `claude/relaxed-meitner-5bmhpz`.

**What a recorder gets.**
- **`mind::archive`** in `libmind`:
  - `Writer::open` for a camera under a prefix;
  - `begin`, `write` and `commit` for each segment;
  - for a reader: `generations`, `segments`, `find`, `read` and `check`.
- **How segments are kept.** A segment is an object in the store. Its info gives the camera, the number, the monotonic start and end, the calendar time with its source, the size and the SHA-256.
- **After a cut.** A segment whose commit returned reads back whole after a reset. The one in progress is reported begun and not committed, and the writer goes on after it.
- **Rotation.** When there is no room, or a domain's limit refuses, the writer removes the oldest generation.
- **An example.** `blocks archive record`, `bench`, `list`, `check` and `find` show it from the shell.
- **For APP (205-APP-0196).** The archive keeps bytes and does not know the format. A Motion JPEG or AVI writer would give it its segments: it does not repair a container.

**What it is not.** Its figures are QEMU's under TCG in this container, not a board's (MC-12.1). Three writers at 512 kbit/s each held their rate on x86_64 and aarch64. The table in recorder.md gives each figure with its configuration. Nothing was run on the A733.

**307-STO-0063, the board's part, still waits on two things:**
- a medium the A733 writes natively;
- an operator's window through MOB.

Within it:
- the Linux demonstration's SSD and the recovery card are never written;
- the boot selector, the partitions and the cameras are left as they are.

MOB, when a disposable medium and a window exist, the issue says what would run.
