# 310-APP-0373 — `recovery renew <layout> [--copy]`: a store of another layout erased for a new one, from the console

**Type:** task, tools (`recovery/`, the shell's question) · **Owner:** tools track (`APP`), made by `STO` on its branch · **Priority:** P2 · **Status:** in progress (2026-12-30: the draft on STO's branch read and agreed to) · **Blocked by:** [310-STO-0068](310-STO-0068-a-store-of-another-layout-written-again-on-its-machine.md) (`blockstore.wit` 2.11 `renew`), with which it lands · **Main task:** [310](310-the-index-on-the-medium.md) · **Roadmap:** track B / 310 · **Constitution:** MC-4.13, MC-9.3, MC-12.4

## Problem

Layout 5 of the store refuses a store of layout 4 and leaves it as it is. A person at the machine has no command that writes it again (310-STO-0068). The right to do that is `BADGE_RECOVER`, whose client only `recovery` gets, and the shell asks each time.

## Plan

1. **`recovery renew <layout> [--copy]`,** without a screen, beside `new` and `open`. It calls `renew` and prints what it erased, or why it did not. The layout is always named: without a number it prints the usage, and a store of another layout than the one named is left as it is. The exit status is as for the others: 0 done, 1 refused, 2 usage, 3 no client.
2. **The shell's question** for this client says that it may erase a store of another layout, beside what it says of keys.
3. **`tests/recovery_host.rs`, `docs/tools`** in both languages, and `help recovery`.

## Acceptance criteria

- [x] Host: the words of the command, with and without `--copy`, without a number and with a wrong one; each refusal of the store in its own words.
- [x] QEMU, x86 and aarch64: the shell's question as it is written now; a store of layout 4 refused, erased by `recovery renew 4`, open after it and after a restart (with 310-STO-0068).

## Related

[310-STO-0068](310-STO-0068-a-store-of-another-layout-written-again-on-its-machine.md) · [308-APP-0122](../issues-done/308-APP-0122-a-recovery-key-shown-once-and-typed-back.done) (`recovery`)
