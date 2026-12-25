# 000-KRN-0448 — One worker for a program that asks for it

**Type:** loader, libmind · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-24) · **Blocked by:** — · **Roadmap:** A / 259, 266, 267 · **Constitution:** MC-11.11, MC-3.11, MC-3.13

**Asked by:** APP, for [259](../issues-done/259-spreadsheet.done) (`calc`), then [266](../issues-done/266-a-reader-for-texts-and-books.done) (`read`) and [267](267-camera-and-gallery.md) (`gallery`)

## Problem

- These programs parse `.xlsx`, `.ods`, `.docx`, `.epub` and pictures in the task that holds the file's directory, the clipboard and a window. `nnd` parses in a worker that holds the file's bytes and an output buffer alone.
- `WORKER_START` answers `ERR_RIGHTS` to a program the owner did not name in `data/memory.conf`.

## Plan

1. **`more::WORKER`** (bit 2 of the request note's second word; bit 1 is 205-KRN-0429's).
2. **The loader** starts a program that asks it with `SPAWN_WORKERS` and a task quota of 1: one worker at a time.
3. **Nothing more:** `SPAWN` needs a right no application has. The worker's image, stack and memory come out of the program's own memory quota, and it holds what the program hands it.

## Acceptance criteria

- [x] A program with the note and without the owner's line starts one worker and is refused a second at the same time, on both architectures.
- [x] A program without the note is refused, as before.
- [x] `docs/api`, the profile and the README say it.
- [x] `calc` parses files from outside in a worker (APP's part, [259-APP-0335](../issues-done/259-APP-0335-files-read-in-a-worker.done)).

## Progress, 2026-12-24

Made on `claude/000-KRN-0446-a-windows-size-before-its-title`. The kernel and the ABI are unchanged. The workers check (`smp` suite) has a program with the note: on x86-64 with 4 CPUs and with 1 it started one worker and was refused the second (QEMU 8.2.2). On aarch64 with 4 CPUs the same check passed on acc1 on 2026-12-25, at a1cde235cd (QEMU, TCG).

**Costs and bounds:**

- The kernel keeps a copy of the program's file for its workers, charged to the program's memory quota. A program that needs all of its quota asks for that much more.
- An installed application cannot ask: a line of its manifest carries the first word of requests alone.

**Landed in round 260** (`main` ba5a39fcfcda, 2026-12-25; gate `r260`). APP's part, `calc`'s worker, is 259-APP-0335 (2026-12-25), on APP's branch until it lands.

## Related

[262-KRN-0163](../issues-done/262-KRN-0163-workers-on-several-cpus.done), [100005-KRN-0416](100005-KRN-0416-a-second-word-of-program-requests.md).
