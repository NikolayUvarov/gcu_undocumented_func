# 000-KRN-0339 — The loader's list holds every program on the disk

**Type:** `loader`, IDL · **Owner:** `KRN` · **Priority:** P1 · **Status:** open (2026-12-09), in progress (2026-12-12) · **Blocked by:** — · **Main task:** — · **Constitution:** MC-12.3, MC-12.4

## Problem

- **The bound.** `idl/loader.wit` answers `list` with `list<program, 128>`. `loader`'s `programs()` pushes each `*.elf` of the booted slot with `List::push`, which returns `false` when the list is full; the loader ignores it.
- **How close it is.** aarch64's slot built with the fixtures holds 124 programs and services (2026-12-09, round 213's tree): four more, and `list` drops some without a word.
- **Which ones would be dropped.** The ones past 128 in the order `vfs_server` reads the directory. That order is the one QEMU's vvfat read its host directory in (`make_usb_image.py`), or the one the updater wrote, so it changes between images.
- **The shell's own bound.** The shell's `list` holds 64 already (APP's, `issues/requests-APP.md`). It was found when round 213's gate dropped `app2` there ([000-KRN-0336](../issues-done/000-KRN-0336-the-aarch64-usb-images-log-partition-check.done)).

## Plan

1. **A paged list** in a new minor version of `loader.wit`. For example, `list-from: func(start: u32) -> list<program, 64>`, in the order of names, with the total, so a client reads every entry in a stable order. `list` stays and says nothing new.
2. **No silent drop.** `programs()` counts what it could not hold and logs it once.
3. **The clients.** `libmind` reads the pages. The shell and `wm` are APP's: a request names the new call.
4. **A test** with more than 128 programs on the disk: copies of one ELF under other names, made by the test on its own disk. `list -l` counts them all.

## Progress (2026-12-12)

The plan's step 1 is made with a cursor instead of a start index, so that the loader needs no heap. It is on `claude/000-KRN-0339-loaders-paged-list`.

- **`loader.wit` 1.12, `list-after: func(name: string<16>, size: u64) -> list<program, 64>`.**
  - It gives the first 64 programs after (`name`, `size`), in the order of names, then sizes.
  - A client asks from `""` and 0, then after the last one it got, until a page holds fewer than 64.
  - The loader keeps one page while it reads the directory once (`common/page.rs`, with no heap). A disk changed between two pages shows no program twice.
  - Two programs with the same 16-byte name and the same size are listed once.
- **`list` is unchanged:** the first 128 programs the directory gives. When the disk holds more, the loader logs it once: `[LOADER] list: N PROGRAMS ON THE DISK, THE FIRST 128 GIVEN; list-after GIVES EVERY ONE`.
- **The client:** `libmind`'s `mind::process::each_program` reads the pages. `check`'s "programs on the disk" reads through it.
- **Its tests:**
  - `tests/page_host.rs`: every item once and in order, 300 items in pages of 4, duplicates held once, an empty disk;
  - the `bench` suite compares `check`'s count with the disk's.
- **Tested on the session's machine,** QEMU 8.2 TCG, aarch64 with the fixtures:
  - **the branch alone** (127 programs: 75 applications and the services): the `bench` and `normal` suites passed. `check` read all 75 through two pages, and the shell's `list` named them all;
  - **the branch merged with round 228's candidate 24b7aad8b** (130 `.elf`, 129 programs):
    - `check` read all 77 applications through `list-after`, past `list`'s 128;
    - the shell's `list`, still on `list`, named 76: it missed `ping` and said "THE LOADER LISTS 128 PROGRAMS AT MOST", so 000-APP-0170's test failed, as foreseen below.
  - Criteria 1 and 3 are met in QEMU. Criterion 2 is met for `check`; for the shell it waits on APP's part.
- **In `main` since round 228** (22a6170c8, 2026-12-12): `loader.wit` 1.12, `list-after`, `each_program` and `check`'s count, after a green gate on candidate f816f4975. Round 228 left out the requests that add programs (DEV's, COM's and AGT's), because they take aarch64's disk to 128 programs or more.
- **APP's part:** the shell's `list`, `wm`'s menu and `console` still call `list`. The request for them to call `each_program` is APP's to make. Their `000-APP-0170` test fails once the disk's programs reach 128, which aarch64's disk with the fixtures does with `mgit` and `msg` (round 228).

## Acceptance criteria

- [ ] `loader.wit`'s new version lists more than 128 programs, in the order of names; the old `list` is unchanged.
- [ ] A disk with more programs than a page lists them all; the count is exact (a QEMU suite on x86 and aarch64).
- [ ] The loader logs a list it had to cut, if any call still cuts one.

## Related

- [000-KRN-0336](../issues-done/000-KRN-0336-the-aarch64-usb-images-log-partition-check.done): where the shell's 64 showed.
- `issues/requests-APP.md`: the shell's `list` bound.
