# 100004-LNK-0054 — `build_and_write.sh --mmc-write`: a board's card that `sunxi_mmc` may write

**Type:** tooling (`scripts/build_and_write.sh`) · **Owner:** `LNK` · **Priority:** P1 · **Status:** open (2026-11-29) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-12.1

## Problem

`init` passes ` ro` to `sunxi_mmc` unless the card's `link.conf` holds the word `mmc-write` (100004-KRN-0299). The boards' cards are read-only, so:
- `log:` keeps no boot's log;
- `put`, `get`, `list` and `stat` over the link are refused (100004-MOB-0004);
- an update has nowhere to go.

The writer had no way to put the word on a card. The maintainer would have had to edit `link.conf` by hand. The phone stand-in's next step, after USB, is writes to the card (the maintainer's order, 2026-11-29).

## Plan

1. **`--mmc-write`:** the word in a board's `link.conf`. It implies `--link`, and it is refused without `--board`.
2. **Tests:** in `tests/build_and_write_args_test.py`.
3. **Docs:** `docs/write-disk.md` and `_RU`.
4. **On a board** (MC-12.1), with a card written with it:
   - `[SUNXI_MMC]` without `READ-ONLY BY ITS ARGUMENT`;
   - `log:` gets `BOOT0001.LOG`;
   - a 64 KiB `put` and `get` compare over the link.

   That last check is 100004-MOB-0004's first criterion, and 100004-MOB-0005's writes.

## Acceptance criteria

- [x] The writer's tests: the word with `--link-dev` and alone, and the refusal without `--board`.
- [ ] On a board, a card written with `--mmc-write`: the log on the card, and `put` and `get` of 64 KiB compared.

## Related

[100004-MOB-0005](100004-MOB-0005-the-allwinner-mmc-controller.md), [100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md), [100004-LNK-0053](100004-LNK-0053-a-missing-name-answers-not-found.md).
