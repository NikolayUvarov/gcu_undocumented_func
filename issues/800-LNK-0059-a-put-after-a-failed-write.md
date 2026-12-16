# 800-LNK-0059 — a put after a failed write starts afresh, instead of being refused on every try

**Type:** `linkproto`, `link` · **Owner:** `LNK` · **Priority:** P1 · **Status:** in progress (2026-12-16: the endpoint's fix and its host test on `claude/800-LNK-0059-a-put-after-a-failed-write`; QEMU suites not run yet) · **Blocked by:** — · **Main task:** [800](800-mind-link.md) · **Roadmap:** track H · **Constitution:** MC-12.1, MC-12.2

## Problem

Seen on the A733 board on 2026-12-16, in the second bench boot of 1216b ([205-DRV-0141](205-DRV-0141-the-a733s-aic8800-wi-fi.md)), over effector485:

1. A `replace` of `aic8800` (232888 bytes) failed with `refused: the other end's storage failed (code 3)` while `ram:link/` held about 8 MB. link's log: `RECEIVING replace/aic8800-r2b.elf`, then `REFUSED CHANNEL 2 KIND 11: CODE 3`.
2. After room was made, the same `replace` was refused with `code 5`: `REFUSED CHANNEL 2 KIND 11: CODE 5`, with no `RECEIVING` line. Every later try of that name would have been refused the same way.
3. The same file under another name went through.

Why: a put that the line cut is resumed by the next `PUT_OPEN` of the same name and size. `linkproto`'s endpoint answers with what it counted as written and does not create the file again. A write that failed in the store was not counted. But link's store (`link/src/main.rs`) gathers writes into a 16 KiB buffer before it writes them out, so when it failed it had already taken part of those bytes. Its next expected offset was past the endpoint's count, so every resumed `PUT_DATA` was refused as `BAD_REQUEST`.

## Plan

1. The endpoint drops a put whose write the store refused: the next `PUT_OPEN` of that name creates the file again and starts at 0. A put the line cut still resumes.
2. A host test with a store that gathers as link's does and a volume that fills.
3. Left for later, not in this task: link's store keeps the part file of a put whose write failed until the same name is put again. A put under another name leaves it in `ram:link/` (memory on a live boot).

## Acceptance criteria

1. `linkproto/tests/link.rs`: `a_put_after_a_failed_write_starts_afresh` fails without the fix (`Refused(5)`) and passes with it; `interrupted_put_resumes` still passes.
2. `linkproto` and `tools/mindlink` host tests pass.
3. The QEMU suites that run link pass before the landing request.

## Progress, 2026-12-16

- `linkproto/src/app.rs`: on a failed `write_at`, the endpoint forgets the put (`writing = None`) and returns the store's code.
- `linkproto/tests/link.rs`: the test `Disk` can hold a put as link's store does (`Store`: a 16 KiB-style buffer and a volume of fixed room). The new test puts 50,000 bytes into 20,000 bytes of room (`Refused(IO)`), makes room, and puts the same name again: it starts at 0 and the bytes read back.
- Host results on LEG9: the new test failed with `Refused(5)` before the fix, as on the board; after it, `linkproto` 27 tests and `tools/mindlink` 3 + 17 + 1 + 11 + 6 tests passed. Host results only (MC-12.2); no QEMU suite or board run yet.

## Related

- [205-DRV-0141](205-DRV-0141-the-a733s-aic8800-wi-fi.md): where it was seen.
- The resume of a put the line cut: `interrupted_put_resumes` in `linkproto/tests/link.rs`.
