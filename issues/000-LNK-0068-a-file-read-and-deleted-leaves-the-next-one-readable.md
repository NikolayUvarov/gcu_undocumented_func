# 000-LNK-0068 — A file read over the cable and then deleted leaves the next one readable

**Type:** `link`, tests · **Owner:** `LNK` · **Priority:** P3 · **Status:** in progress (2026-12-30) · **Blocked by:** — · **Roadmap:** H / 205, 800 · **Constitution:** MC-12.1, MC-12.3

**Asked by:** DEV (2026-12-30, in `agy/650-DEV-0001-950-COM-0003-mbp-cable-verified`), for [800](800-mind-link.md)

## Problem

On the MacBook Pro (release 202612130732, e1dca7872) a file was read over the cable and deleted. Every later read then failed with `REFUSED CHANNEL 2 KIND 14: CODE 2`. DEV found why:

- `link` keeps the last file it sent open, and opened the next one before it let the old one go.
- `vfs_server` closes the handles of a deleted file, and gave the freed number to the next one. So `link` closed the new file by the old one's number.

`main` has no such failure since [000-KRN-0451](../issues-done/000-KRN-0451-a-closed-file-handles-number.done) (2026-12-25): a closed handle's number is never another file's. The MacBook's release is older than that.

## Plan

1. `link` closes the file it sent last before it opens the next. It is right with any file service.
2. The `link` suite reads and deletes three files in turn, each read back whole.

## Acceptance criteria

- [x] Reading, deleting and reading the next file works in the `link` suite (x86-64 and aarch64, a802b6b06, 2026-12-30).
- [ ] The MacBook Pro shows it with a release that holds 000-KRN-0451.

## Related

[000-KRN-0451](../issues-done/000-KRN-0451-a-closed-file-handles-number.done), 650-DEV-0023.
