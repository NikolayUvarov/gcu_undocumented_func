# 000-LNK-0067 — A program started over the cable gets the parser, TLS and a place for its files

**Type:** `link`, tests · **Owner:** `LNK` · **Priority:** P2 · **Status:** in progress (2026-12-30) · **Blocked by:** `init`'s part (KRN, asked 2026-12-30) · **Roadmap:** H / 205, 801 · **Constitution:** MC-2.3, MC-3.4, MC-12.1, MC-12.3

**Asked by:** MOB (2026-12-14), for [801](801-the-bench-stays-manageable.md)

## Problem

On the Ryzen ([boot 154](../issues-audit/2026-12-14-ryzen-hardware-audit.md#boot-154-on-5-ghz)) `link` started `get` with `LENT NETWORK`, and it ended with `GET: THE ANSWER: Parser`, exit 56. From the console the same `get` works.

- `get` asks for the network, the parser, TLS and the user's files. `link` lends a program only the Wi-Fi station's client, the system monitor's and a flow.
- `init` gives `link` no client of the parser or of TLS, so `link` has none to lend.
- Nothing said what was missing until the answer had come over the opened flow.

## Plan

1. **`link`** lends a program that asks for it:
   - the parser's client, which holds nothing;
   - TLS, only with a flow, and with the badge that never signs in as the device;
   - for its files, a client of its own confined to `link`'s directory, `data/link/` (`ram:link/` on a live boot). Whoever holds the cable may write there already, so nothing new is reached. The client ends with the program.
2. What `link` cannot lend is logged by name before a flow is asked for.
3. `link` remembers the SHA-256 of the files it received. A program may now change them, so what it remembers is dropped while such a program runs and once it has ended.
4. **`init`** (KRN) gives `link` the two clients.

The rules for shell lines over the cable do not change. Neither do the policy's: a program the policy does not name gets no flow, and nobody is asked, as `link` has no user.

## Acceptance criteria

- [ ] Over the cable `get -o FILE https://…` saves the file in `data/link/`, and its SHA-256 is the server's.
- [ ] `stat` over the cable answers with the new digest when a program has replaced a file put before.
- [ ] A path outside the directory, another volume and an address the policy does not name are refused.
- [ ] Without `init`'s clients the log names what is missing, before a flow is opened.
- [ ] The program's client of the files ends with it.
- [ ] The `link` suite passes on x86-64 and aarch64.
- [ ] A run on a real machine over effector485.

## What it does not do

- `-O` of `get` writes to `ram:`, which `link`'s programs do not reach on an installed boot: `-o FILE` it is.
- A program that asks for its file alone (`REQUEST_FILE`) still gets none over the cable.

## Related

[801-LNK-0044](801-LNK-0044-the-cable-updates-everything-with-no-permission-words.md), [800-LNK-0012](../issues-done/800-LNK-0012-the-developer-mode.done), 000-NET-0048 (`get`), 351-KRN-0034 (TLS lent), 109-KRN-0042 (the parser lent).
