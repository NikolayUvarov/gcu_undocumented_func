# 100005-KRN-0416 — A second word of program requests: `MINDREQ2`, `loader.wit` 1.13 and `more::BENCH`

**Type:** `libmind`, `loader`, IDL · **Owner:** `KRN` · **Priority:** P2 · **Status:** open · **Blocked by:** [100005-KRN-0415](100005-KRN-0415-the-shells-bench-client-of-the-effector-gateway.md) (the shell's `SLOT_BENCH`) · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.4, MC-12.7

## Problem

APP's question of 2026-12-17 (`KRN/2026-12-17T0729Z-APP-0415-the-request-word-is-full.md` on `internal-dev-messages`), for 100005-APP-0213 (panelgrid) and [100005-MOB-0078](100005-MOB-0078-panelgrid-tool.md).
- 0415 gives the shell a `BADGE_BENCH` client of `effector_gw` in `SLOT_BENCH`, and leaves to APP the request flag by which a program asks for a copy.
- No flag is free: `mind::process`'s request flags use all 32 bits of the note's word (`REQUEST_UPDATE_READ` is bit 31).
- Lending by the program's name alone (APP's second way) would give the bench lines to any program loaded under that name, so it is not taken.

## Plan

1. **The note (MC-12.4).** `.mind_request` becomes `MINDREQ2`: the magic, the flags word, the memory quota, then a second word of flags, 20 bytes, little-endian.
   - `mind::request!` takes `more:` beside `memory:`; the second word's flags live in `mind::process::more`, apart from the first word's, so that one word's flag cannot be written into the other.
   - The first is `more::BENCH` (bit 0): a copy of the shell's `SLOT_BENCH` client, in the program's `SLOT_BENCH`.
2. **The loader.** It reads `MINDREQ2`. A program with a `MINDREQ1` note is refused with a message naming `MINDREQ1` (the rule before the first release; every program in the image is built again with the new note).
   - **Signed applications** (`data/apps/`, 750-KRN-0169): a manifest line carries the first word alone, so an application that asks anything in the second word is refused (`ASKS IN THE SECOND WORD, WHICH ITS MANIFEST CANNOT CARRY`). A manifest format with the second word waits for an application that needs one.
   - The boot manifest's file lines (`sign_manifest.py`, `mbuildd`) keep the first word and the memory; the file's digest covers the note whole.
3. **`loader.wit` 1.13 (MC-12.7).** `inspect-more-requests: func(name) -> result<u32, error>`, the second word, beside `inspect-requests`, which is unchanged. Generated with `scripts/mind_idl.py`. The callers of `inspect-requests` (`wm`, `fm`, the shell, `console`, `link`) are not touched.
4. **The signing tools** read the new note: `scripts/sign_manifest.py` and `mbuildd`'s release signing (`tools/mbuildd/src/release_sign.rs`), both UPD's.
5. **The docs.** `docs/api` (the note, `loader.wit` 1.13, `more::BENCH`).
6. **APP's side**, in 0213: the shell asks `inspect-more-requests` and lends a copy of `SLOT_BENCH` to a program that has `more::BENCH`, without asking the user (the bench lines are the owner's own rule in Effector); `granted("bench")`.

## Acceptance criteria

- **Host tests.** The note's layout and both words; reading refuses `MINDREQ1`, a short note and another magic; the signing tools read `MINDREQ2`; `loader.wit`'s generated code is the committed one.
- **QEMU, x86 and aarch64.** Every program starts with the new note (the usual suites). The installed applications check (`modes`) refuses an application asking `more::BENCH` and one with a `MINDREQ1` note, the loader's log naming why.
- **`inspect-more-requests`** answers a program's second word: shown by the shell's side in APP's 0213, its first caller.
- **With APP's 0213:** panelgrid holds the bench client and no other program does.

## Progress (2026-12-17)

Made on `claude/100005-KRN-0416-second-request-word`, on top of 0415's branch.
- **Host tests:**
  - `request_note_host`: 6 tests, covering the layout, both words, `More`, `MINDREQ1` refused by name, a short or other note, and the signing tools' magic;
  - `idl_host` (11), `idl_fuzz_host` (3), `boot_abi_host` (9), `services_host` (25) and `tests/runtime.rs` (48) pass;
  - `scripts/mind_idl.py --check` is up to date;
  - `tests/manifest_test.py` reads the requests of a built `blocks.elf`. Its Ed25519 comparison with the `cryptography` library errors in this container (no `_cffi_backend`), as it does without this change.
- **x86 QEMU** (local, the container's QEMU): `--suites modes,services`, 16 PASS. The installed applications check refuses `g` (`ASKS IN THE SECOND WORD, WHICH ITS MANIFEST CANNOT CARRY`) and `h` (`A MINDREQ1 NOTE: BUILT BEFORE MINDREQ2, BUILD IT AGAIN`), each in the loader's log. The first run found `h` refused at the shell's `inspect-requests` without a log line; the loader now logs it there too.
- **aarch64:** not run locally; the gate runs it.
- **After round 250** (`main` 5b5eded3d18a, with 0415, merged as 5ce4377b29):
  - `request_note_host` 6, `boot_abi_host` 9, `services_host` 25, `runtime` 48 and `land_test` pass;
  - `mind_idl.py --check` and the kernel budget (9002 of 9002) are clean;
  - the x86 build passed, and `--suites modes,services` gave 16 PASS again (the same refusals of `g` and `h`).

## Progress (2026-12-19)

**Landed in round 251** (`main` ffb2d11175ec, request `7053a4e2b8`). Gate r251b on candidate f415885bcc9a was green on both architectures. Its groups "x86: the updater and the modes" and "aarch64: the updater and the modes" include the `modes` check, which refuses a `MINDREQ1` note and an application asking `more::BENCH`. This meets the QEMU criterion on aarch64 as well, which was not run locally.

Left: `inspect-more-requests` shown by its first caller, and panelgrid as the only holder of the bench client. Both wait on APP's [100005-APP-0213](100005-APP-0213-panelgrid-on-one-screens-whole-raster.md).

## Related

[100005-KRN-0415](100005-KRN-0415-the-shells-bench-client-of-the-effector-gateway.md), [100005-EFF-0049](100005-EFF-0049-panelgrids-controls-through-effector.md), 100005-APP-0213, [000-KRN-0170](../issues-done/000-KRN-0170-a-programs-own-data-directory.done) (`REQUEST_OWN`, given by name by the loader).
