# 000-LNK-0067 — A program started over the cable gets the parser, TLS and a place for its files

**Type:** `link`, tests · **Owner:** `LNK` · **Priority:** P2 · **Status:** in progress (2026-12-30: done in QEMU with `init`'s part, 000-KRN-0463; a real machine is open) · **Blocked by:** — · **Roadmap:** H / 205, 801 · **Constitution:** MC-2.3, MC-3.4, MC-12.1, MC-12.3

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

- [x] Over the cable `get -o FILE https://…` saves the file in `data/link/`, and its SHA-256 is the server's.
- [x] `stat` over the cable answers with the new digest when a program has replaced a file put before.
- [x] A path outside the directory, another volume and an address the policy does not name are refused.
- [ ] Without `init`'s clients the log names what is missing, before a flow is opened.
- [x] The program's client of the files ends with it.
- [x] The `link` suite passes on x86-64 and aarch64.
- [ ] A run on a real machine over effector485.

## Evidence

- `link` suite at a802b6b06, 2026-12-30: aarch64 passed; x86-64 on 4 CPUs passed on its third run. The two before it lost the first piece of a program's output while builds loaded the machine: a program waits half a second for `link` to take each piece, then drops the rest of it. A cut of the suite that starts the program 12 times kept every output on a quiet machine. The cause is likely, not shown.
- The suite's `get` runs against its own HTTPS server, from the policy's line for it. The case without `init`'s clients is in the code and no test shows it: its criterion stays open.

- The MacBook Pro over effector485, 2026-12-30, 21:38 UTC, a bench release of `main` with this change: `get` was started with the parser and the files lent. The machine's network policy does not name `get`, so it got no flow: `[NETPOLICY] REFUSED get: NO POLICY`, exit 6. That is the rule working, not a fetched file: the last criterion stays open until a policy on such a machine names `get`, which is its owner's to write.

## What it does not do

- `-O` of `get` writes to `ram:`, which `link`'s programs do not reach on an installed boot: `-o FILE` it is.
- A program that asks for its file alone (`REQUEST_FILE`) still gets none over the cable.

## Related

[801-LNK-0044](801-LNK-0044-the-cable-updates-everything-with-no-permission-words.md), [800-LNK-0012](../issues-done/800-LNK-0012-the-developer-mode.done), 000-NET-0048 (`get`), 351-KRN-0034 (TLS lent), 109-KRN-0042 (the parser lent).
