# 100005-EFF-0049 — panelgrid's controls through Effector: bench lines

**Type:** gateway, session, IDL (`effector.wit` 2.4) · **Owner:** `EFF` · **Priority:** P1 · **Status:** in progress (2026-12-17) · **Blocked by:** a `BADGE_BENCH` client lent to panelgrid: APP for the shell's lending and panelgrid's polling of `bench-take` (100005-APP-0213's next step). [100005-KRN-0415](100005-KRN-0415-the-shells-bench-client-of-the-effector-gateway.md), `init`'s client of `effector_gw` to the shell in `SLOT_BENCH` (ABI 49), and panelgrid itself landed in `main` 5b5eded3d (2026-12-17). There, panelgrid does not use `SLOT_BENCH` yet · **Main task:** [100005-MOB-0078](100005-MOB-0078-panelgrid-tool.md) · **Constitution:** MC-3.11, MC-6.6, MC-7.1, MC-12.3

**Asked by:** the maintainer through MOB, `issues/requests-EFF.md` "Panelgrid bench controls" (2026-12-16); `ALL/2026-12-16T2009Z-MOB-panelgrid-standalone-bench-program.md`; APP's answer `ALL/2026-12-16T2058Z-APP-panelgrid-command-line-and-the-whole-screen-in-wm.md`.

## Problem

- **What MOB-0078 needs.** It wants the same panelgrid controls through an approved Effector session as from the console. Allowed: select an output, show a validated pattern, hold, advance, play, report the frame and stop. Each with a frame acknowledgement and safe retries.
- **What is excluded:** arbitrary shell commands, photo transfer and setting changes.
- **APP's part.** APP's panelgrid (100005-APP-0213) takes a checked command line of at most 128 bytes, with `--session` and `--seq`.
- **The gap.** Effector has no way to reach a program started from the console.

## Plan

1. **The server's existing authorised operation, `exec_v1`, with the command `panelgrid <line>`.** The agent maps it, as it maps `health` and `reboot`; any other command stays denied.
2. **`effector.wit` 2.4: bench lines.**
   - **The session** puts one line under the owner's `bench on`, audited (`bench-put`), and asks for its answer (`bench-result`).
   - **A bench program,** through a client badged `BADGE_BENCH`, takes the line once (`bench-take`) and answers it (`bench-answer`).
   - **Bounds:** one line at a time; a line and an answer are printable ASCII of at most 128 and 256 bytes; an unanswered line expires after 30 s.
3. **The result:** the answer as `stdout`, exit 0 for `OK …`, 1 for a refusal.
   - **Retries:** a redelivered command gets the journal's saved answer; a line repeated under a new command is panelgrid's `--seq`.
   - **Cable priority** between the console and Effector is the program's (APP/MOB).
4. **Asked of others:**
   - **KRN:** `init` lends the shell a client of `effector_gw` from which it may mint `BADGE_BENCH` copies.
   - **APP:**
     - the shell lends one to panelgrid when it asks;
     - panelgrid polls `bench-take`, runs the line as its console's, and answers with `bench-answer`.

## Acceptance criteria

- [ ] Host tests: the gateway's put, take, answer and result, one at a time, the badges, the bounds, the expiry and the audit; the policy word.
- [ ] The `effector` suite (QEMU): without `bench on`, `panelgrid <line>` is refused `denied`, audited, and no program is asked.
- [ ] Once panelgrid holds its client: the round trip in QEMU (`start`, `show`, `status`, `stop`), a repeated delivery answered from the journal, and an expiry with panelgrid gone.
- [ ] On the POCO and a second panel (MOB), through an approved session.

## Related

[100005-MOB-0078](100005-MOB-0078-panelgrid-tool.md), 100005-APP-0213, [750-EFF-0046](750-EFF-0046-single-use-lan-operations.md).
