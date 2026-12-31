# 000-KRN-0463 — `link` holds the parser's client and TLS to lend a program it starts

**Type:** `init`, profile · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-30) · **Blocked by:** — · **Roadmap:** H / 205, 801 · **Constitution:** MC-2.3, MC-3.1, MC-3.4, MC-12.3

**Asked by:** LNK, 2026-12-30, for its 000-LNK-0067.

## Problem

`get` started over the cable on the Ryzen opened its flow and then ended with `GET: THE ANSWER: Parser`, exit 56. From the console the same `get` works. The shell lends it the parser and TLS. `init` gives `link` neither, so `link` has none to lend.

## Plan

At each start of `link`, beside the clients of 801-KRN-0247:
1. `parse`'s client in `SLOT_PARSE`. It holds nothing.
2. `tls`'s client badged `BADGE_TLS_NO_DEVICE` in `SLOT_TLS`, the one the shell lends programs. It never signs in as the device, and without a flow it reaches nothing.

Both services start after `link`: their endpoints are made first and answer once the services run, as the others' do. `link` lends them and uses neither (000-LNK-0067). The profile says what the cable's holder gets by it.

## Acceptance criteria

- [x] `init`'s line of the cable's clients names both, in the `link` suite, on x86-64 and aarch64.
- [x] LNK's check passes with this change: a file fetched over HTTPS by a program started over the cable has the server's SHA-256; an address the policy does not name is refused.
- [x] `docs/profile/bootstrap.md` and `docs/profile/threat-model.md` say what `link` holds and what the cable's holder gets.

## Evidence

The `link` suite at a802b6b06 (this change merged into 000-LNK-0067's branch), 2026-12-30, on x86-64 with 4 CPUs and on aarch64. The runs, with two on x86-64 that failed before, are in [000-LNK-0067](000-LNK-0067-a-program-over-the-cable-gets-its-parser.md).

## Related

[801-LNK-0044](801-LNK-0044-the-cable-updates-everything-with-no-permission-words.md), 351-KRN-0034 (TLS lent), 109-KRN-0042 (the parser lent), 801-KRN-0247 (the cable's clients).
