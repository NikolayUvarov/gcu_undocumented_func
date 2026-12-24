# 000-KRN-0433 — The programs' request words in the loader's list

**Type:** `loader`, `idl` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-24) · **Blocked by:** 264-KRN-0358 (`loader.wit` 1.14 and the loader's note reader), in `main` since round 257 · **Roadmap:** H / 205 · **Constitution:** MC-3.11, MC-6.3, MC-12.4

**Asked by:** APP, `KRN/2026-12-23T1257Z-APP-request-the-programs-request-words.md` on `internal-dev-messages`, for [205-APP-0193](205-APP-0193-the-pointer-ahead-of-the-background.md)

## Problem

- `wm` sorts its menu and touch launcher by each program's request word. It asks `inspect-requests` once per program, and the loader opens the program's file and reads its note each time.
- APP measured `[WM] PROGRAMS: 77 IN 8 CATEGORIES IN … MS` in QEMU (TCG, 4 CPUs): 3.5 to 7.7 s in the `hub`, `net`, `wm` and `tablet` suites, 13.6 to 49.4 s in `latency` at 3440 × 1440. That is about 30 ms a program at the least.
- Each call blocks `wm`'s loop, so a key or a pointer move that comes meanwhile waits for it. A program has one thread and `ipc` calls are synchronous, so `wm` cannot move the reads away.

## Plan

APP's first way: `list-after` answers with the words. The loader does the reading, and not on a client's time.

1. **`loader.wit` 2.0** (planned first as the next minor version; the layout of an answer changes, which `docs/idl/README.md` allows a major one alone): `list-after`'s record gains the first request word and whether the loader knows it yet. The older record goes, with the transition in the header (MC-12.4).
2. **The loader** reads the programs' notes between its requests, one program a turn, after its start. A page of 64 read at once would hold every launch back for about 2 s, so no call waits for a read.
3. **What a launch uses stays a fresh read.** `inspect`, `inspect-requests`, `inspect-more-requests` and the sessions read the file each time, as now. A kept word is for a menu only: a file replaced by one of the same name and size could make it stale, and no grant may rest on that (MC-3.11).
4. **A word is kept by name and size** and forgotten when a listing no longer has the pair.
5. **Measure first on 264-KRN-0358.** Its loader finds the note through the program headers and not through the section names, so a read may already be cheaper than 30 ms.

APP's part after it: `wm` takes the words from `list-after` and drops its reads a pass (`Programs::step` in `wm/src/main.rs`).

## Acceptance criteria

- [x] `list-after` gives the words of every program on the disk, each marked as known, within a time after the start that the issue records for x86-64 and aarch64 in QEMU. (Below.)
- [x] A launch asked for while the loader reads the words waits for one program's read at most.
- [x] Host tests: a word forgotten when its program changes size or goes; a refused note listed as known with no request, and the refusal logged once.
- [x] A launch and `inspect-requests` answer from the file and never from a kept word. The first text asked for a program replaced by another of the same size, in QEMU. Nothing in the running system can do that: `vfs_server` gives no client the boot root or the running slot to write (`vfs_server/src/zone.rs`). So this rests on the code, where only the lists read the kept words, and on `check`, which compares every listed word with the file's.

## Progress, 2026-12-24

Made on `claude/000-KRN-0433-words-in-the-list`:

- **`loader.wit` 2.0:** `program` has `note` (`unread`, `read`, `none`) and `requests`. `list` and `list-after` both give them. `none` is a service, a refused note, or a name the list cuts at 16 characters, by which nothing starts.
- **`common/words.rs`** keeps the words of up to 512 programs by name and size, without a heap. A program past them stays `unread`, and a client reads its note as before. `tests/words_host.rs`: 9 tests with the window below.
- **The loader** reads one program's note a turn, at once after its start. After a request it waits 50 ms without another before it reads on, and after a turn it rests as long as the turn took, so it has at most half of a slow disk's time.
- **A note is found in two reads of the file** instead of eight or nine, through a window of 512 bytes. `inspect` and `inspect-requests` use it too, and answer `unreadable` when the drive fails while the note is read, no longer `invalid`.
- **`check`** has the row "request words": every listed word against `inspect-requests`.

Measured on x86-64 before the rest and the window were added (QEMU 8.2.2, TCG, 2 GiB, the test disk of 77 programs and 70 services, this session's 4-CPU container):

| | 1 CPU | 4 CPUs |
|---|---|---|
| Every word read after the loader's start | 2.7 to 5.5 s | 3.9 to 6.4 s |
| The longest turn, the most a request waits | 117 to 199 ms | 124 to 142 ms |
| Harness start to the prompt, with the reading | 10.5 to 11.1 s | 11.0 to 11.9 s |
| The same without it | 11.4 to 11.8 s | 11.5 to 12.5 s |

**What the 50 ms are for.** A launch from the shell is several requests. With a turn between any two of them, eight launches right after the prompt took 267 to 596 ms on 1 CPU, against 215 to 351 ms without the reading. With the wait they took 195 to 257 ms while the loader read and 195 to 226 ms after it.

**With the rest and the window**, the same way: every word after 5.3 to 6.4 s on 1 CPU and 7.9 to 8.3 s on 4, with eight launches among them; the longest turn 99 ms. Eight launches right after the prompt took 205 to 349 ms on 1 CPU and 297 to 421 ms on 4, those after the reading 205 to 360 ms and 266 to 390 ms.

**Why they were added:** "aarch64: tools" ran out of time on acc2 beside another track's build (load 23 to 25 on 8 cores): `svc` waited more than 30 s for `vfs_server`, behind `virtio_blk` answering about 4 requests a second, and the loader's reads stood in the same queue. That the reads made the difference is not shown.

**On a loaded host** (4 busy loops beside the 4 virtual CPUs in this session's container), 32 launches took 1.10 s in the mean with the reading under way, against 1.31 s on a tree without it (`main` b9727747c with three NET branches). So we see no slowdown there.

**On aarch64, before the rest and the window** (QEMU, TCG, 4 CPUs, the `tools` suite's disk on acc2): the words of 90 programs read in 1.6 s, the longest turn 107 ms.

**Passed at 7bd0a3689:** x86-64 "the window manager" (acc1), aarch64 "programs, shell and four CPUs" (acc2), and on this session's container the x86-64 suites `keys` to `iso` of "keys, shell, tools", `check`'s new row among them. The last suite there, `cameras`, fails in that container with and without this change (`camera_sound_check`, told to APP).

**Passed at 2e4f5ccce** (acc1, 2026-12-24): aarch64 "tools" (348 s) and x86-64 "keys, shell, tools" (1,011 s), `cameras` among its suites there.

**Returned from round 257 (2026-12-24).** It was requested as `loader.wit` 1.15, and "host tests" failed twice in the gate: `idl_fuzz_host` did not list the new type `note`, and `idl_host` expects the interface's version. Neither had been run on this branch. On 000-KRN-0434, which stands on this one, "x86: scheduling, isolation, heap" failed as well: the isolation probe calls `list` with 4 KiB, and the longer entries need 8. All three were the same mistake: the answer's layout changed under a minor version, so an old client got `invalid` where it should be told of the version (MC-12.4).

Since then:
- the interface is 2.0, and a call of major 1 is refused with the version status, 0x81;
- `idl_fuzz_host` lists `note`; `idl_host` has the longest answers, 128 programs and a page of 64, with each `note` and word;
- the isolation probe speaks 2.0 and checks that a 1.x call is refused by its version.

**Passed at 2.0** (c54054b40, 2026-12-24, this session's container: 4 CPUs, QEMU 8.2.2, TCG):
- **"host tests":** the 7,554 Rust tests, the crates among them, and every Python and shell test, `gate_test.py` with its 715 calls failing in turn among them. The group was run in three parts. Two faults of the container had stopped it: a `cryptography` package without `_cffi_backend`, and a `TMPDIR` that was a symbolic link;
- x86-64 "scheduling, isolation, heap" (236 s) and "one CPU" (274 s);
- x86-64 "keys, shell, tools" up to `cameras`, which fails in this container with and without the change.

**The suites' memory baseline waits for the reading (2026-12-24).** On 000-KRN-0434, which stands on this branch, `ladybird_kernel` failed once in this session's container: `FRAMES_FREE` 336,088,392 at the end against a baseline of 336,063,272. The baseline was taken 2.4 s after the start, while the loader still read the words. The kernel's counts then held one shared buffer of 20 KiB and a page table more than before and after, so nothing leaked. The same could have failed any suite here. Now a suite's first reading of the heap or of the frame pool waits until the loader stands in its wait and makes no system call for 1.2 s, longer than it rests between two programs (`settle` in `tests/qemu_smoke.py`). Asking the log did not do: `dmesg` is a program, and the suites count theirs from the first, so four groups failed at once on x32-128.

**Passed at 20235768d** (2026-12-24, with `main` of round 257 merged, the baseline's wait in it):
- x32-128, x86-64: "scheduling, isolation, heap" (240 s), "one CPU" (278 s), "16 CPUs" (120 s), "RAM above 4 GiB" (1,589 s);
- acc-1, aarch64: "programs, shell and four CPUs" (644 s), "16 CPUs" (205 s), "tools" (356 s).

**Passed at 0ff227f76** (2026-12-24, that tree with today's `main` merged; after it only the version in `docs/idl/README.md` changed):
- x32-128: "host tests" whole (2,563 s), "host tests, crates", "NRL checks", "network driver without legacy";
- acc-1, x86-64: "keys, shell, tools" (1,020 s, `cameras` among its suites) and "the window manager" (1,202 s).

**Left:** the landing, and APP's part: `wm` takes the words from `list-after`.

## Related

[000-KRN-0339](../issues-done/000-KRN-0339-the-loaders-list-holds-every-program.done) (`list-after`), [100005-KRN-0416](100005-KRN-0416-a-second-word-of-program-requests.md) (the note's second word).
