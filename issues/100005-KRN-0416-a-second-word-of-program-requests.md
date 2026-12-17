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
3. **`loader.wit` 1.13 (MC-12.7).** `inspect-more-requests: func(name) -> result<u32, error>`, the second word, beside `inspect-requests`, which is unchanged. Generated with `scripts/mind_idl.py`. The callers of `inspect-requests` (`wm`, `fm`, the shell, `console`, `link`) are not touched.
4. **`mbuildd`'s release signing** (`tools/mbuildd/src/release_sign.rs`, UPD) reads the new note.
5. **The docs.** `docs/api` (the note, `loader.wit` 1.13, `more::BENCH`).
6. **APP's side**, in 0213: the shell asks `inspect-more-requests` and lends a copy of `SLOT_BENCH` to a program that has `more::BENCH`, without asking the user (the bench lines are the owner's own rule in Effector); `granted("bench")`.

## Acceptance criteria

- **Host tests.** The note's layout and both words; the loader's reading refuses `MINDREQ1` and a short note; `loader.wit`'s generated code is the committed one.
- **QEMU, x86 and aarch64.** Every program starts with the new note (the usual suites); a program asking `more::BENCH` shows its second word through `inspect-more-requests` (a shell or test check).
- **With APP's 0213:** panelgrid holds the bench client and no other program does.

## Related

[100005-KRN-0415](100005-KRN-0415-the-shells-bench-client-of-the-effector-gateway.md), [100005-EFF-0049](100005-EFF-0049-panelgrids-controls-through-effector.md), 100005-APP-0213, [000-KRN-0170](../issues-done/000-KRN-0170-a-programs-own-data-directory.done) (`REQUEST_OWN`, given by name by the loader).
