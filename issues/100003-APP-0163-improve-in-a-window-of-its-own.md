# 100003-APP-0163 — `improve` in a window of its own: the requests, a thread, an answer and a check

**Type:** program (MIND Core) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (done in QEMU on x86 from the shell's window in `wm`; a click on the mark that opens it at once left) · **Blocked by:** — · **Main task:** [100003](100003-mind-hub-requests-conversation-check-and-updates.md), stage 6 · **Roadmap:** track G · **Constitution:** MC-10.2, MC-10.7, MC-11.5, MC-12.1

**Recorded by:** the tools track, 2026-11-29, as stage 6's next part after [100003-APP-0153](100003-APP-0153-the-shells-notice-and-wms-mark.md): the design gives MIND Core's client "commands in the console, then a window in `wm`, then the phone's screen" ([docs/hub/README.md](../docs/hub/README.md), section 2).

## Problem

- `improve` is a console program: each command prints and ends. A user who sees ` HUB 2 ` in `wm`'s top bar is told to type `improve list` in the shell, then `improve show N`, then a `reply` with the question's number and quotes.
- What waits for the user (an agent's question or proposal, a check) is the thing they most need to answer, and the hardest to answer by hand.

## Plan

- **`improve window`:** a text window of its own in `wm`, by `libmind`'s `tui`, as `view` and `fm` draw. `improve` is a console program with no screen, so with no window manager it says where it opens.
  - **The list:** each request's number, state and title, and what waits on it (`a question`, `a proposal`, `your check`, `the admin`). ↑↓, PgUp PgDn, Home End choose; Enter opens; `g` reads it again; Esc ends.
  - **A request:** its title, kind, state and task, its text, then its thread, wrapped to the window; ↑↓ PgUp PgDn scroll. The bottom says what waits and the keys for it.
  - **Answers, typed on the bottom line** (Enter sends it, Esc drops it):
    - `r` a comment;
    - `a` the answer to the agents' open question;
    - an open proposal: `y` accepts it at once, `c` corrects it, `d` declines it (hub-api 3);
    - a check that waits: `1` works, `2` partly, `3` does not work, with what the user saw, on the release this machine runs (the updater's, as `improve check` takes it).
  - After a send, the request and the list are read again, and `data/improve/waiting` kept, as the console's commands do (100003-APP-0153). The status line says what was sent or why not.
- **The logic is `improve/app/src/window.rs`,** with no system call: the list's and a request's rows, the keys and what each asks the program to do, the lines drawn into a `Grid`. `main.rs` does the hub's calls.
- **`wm`'s mark** ` HUB 2 `: a click opens the window.
  - **Not opened by `wm` itself:** a program `wm` starts gets no network, TLS or `parse` from it (`wm/src/main.rs`, `start`), so `improve` started there could not reach the hub.
  - **From the shell** (its window in `wm`, or a console while `wm` runs) the shell lends what `improve` asks for, and with `REQUEST_WINDOW` a client of the window broker. A window no manager shows is marked `STATE_HIDDEN` by the broker: `improve window` then ends, saying to start `wm`, rather than wait unseen; it ends by the exit call itself, as `exit_with` would leave a window of its last lines waiting for a key no manager can pass. Every other command gives the broker's client back at the start: with `REQUEST_WINDOW`, an error of theirs on a console would open that window.
  - **So `wm` asks the shell:** `shell.wit` 1.13 `hub-window`, for the window manager the shell started alone. The shell opens its window if need be and runs `improve window` there as typed (`busy` while a program runs in its front). Without the shell's commands, or when it refuses, the status line names the requests and `improve window in the shell's window`.

## Acceptance criteria

- **Host tests** (`tests/improve_host.rs`): the list drawn and chosen; a request's thread wrapped and scrolled; each key in each state and what it asks; a typed line sent and dropped; what waits named with its keys.
- **The QEMU `hub` suite**, in its part with `wm`: a click on the mark, the shell's window running `improve window`, the list read off the screen with the request whose check waits, the request opened with the check's keys, a comment sent from the window and read back from the hub, Esc twice closing it.
- **`wm`'s host test:** a click on the mark asks for the window (`Action::HubWindow`).
- **Docs:** [docs/hub/improve.md](../docs/hub/improve.md), the design's section 2.

## Progress (2026-11-29)

- **Written:** `improve/app/src/window.rs` (the list, a request, the keys, the typed line, the drawing), `main.rs` (`improve window`, the hub's calls for it, the window's state looked at), `wm`'s mark naming the window; docs/hub/improve.md section 5 and the design's section 2.
- **Returned once** (round r192b, `LANDING/2026-11-29T2358Z-KRN-round-31e776fd.md`): a first way changed the shell to lend a console program's window client from its window alone. `wintest`, a console program that opens windows from a console, then had none, and the `wm` and the keys, shell, tools groups failed. The shell's rule is back as it was; `improve` looks at its window's state instead.
- **Found on the way:**
  - a program `wm` starts gets no network, TLS or `parse` from it, so the window opens from the shell's window, not from the mark;
  - what a program started from the shell's window prints goes to that window, not the serial line, so the QEMU check reads the screen.
- **Tested** in this container, QEMU x86_64, TCG, 4 CPUs:
  - `tests/improve_host.rs`, 8 tests (4 of the window); `tests/wm_host.rs`, 53;
  - **the QEMU `hub` suite**, its part with `wm`: Ctrl+Alt+F5, `improve window` typed in the shell's window opened a window of its own (`"improve" AT 80,1`), listing `Fan noise  [your check]`; Enter opened it with `1 works  2 partly  3 does not work` on the keys row; `r` and a line sent a comment, which the hub's admin read back; Esc back to the list, Esc again and its window went. The rest of the suite passed after it.
  - Not run: a question, a proposal or a verdict answered from the window in QEMU (the host tests cover their keys and what each sends); `improve window` on aarch64.
- **Then the click on the mark** (2026-11-30): `shell.wit` 1.13 `hub-window` (`libmind/src/idl/shell.rs` generated by `scripts/mind_idl.py`), the shell's `hub_window`, `wm`'s `Action::HubWindow`. `tests/wm_host.rs` passes (53); the shell and `wm` build. The `hub` suite now clicks the mark instead of typing the command; its run on this is next.
- **Run on 4024b37cf0** (2026-11-30, `scripts/ci_local.sh --only x86`, after `./02_build.sh`): the window manager group and the keys, shell, tools group passed, `wintest` with them. The network, TLS and Effector group failed in the `hub` suite: `improve` with no command, typed on the serial console, ended with its usage and then waited (`[WINDOW] ENDED (STATUS 1): WAITING FOR A KEY`). With `REQUEST_WINDOW` the shell lends a console program the broker's client on a console too, and `exit_with` opens a window of the last lines for a program that has one, which no manager showed. Fixed in `improve`: its commands but `window` give the client back at the start, and `window` in a hidden window ends by the exit call. The `hub` suite now also types `improve window` on the console with no manager and checks that it says so and ends.

## Related

[100003-APP-0151](../issues-done/100003-APP-0151-improve-on-mind-core.done) (`improve` on MIND Core), [100003-APP-0153](100003-APP-0153-the-shells-notice-and-wms-mark.md) (the notice and the mark), [100003-APP-0155](../issues-done/100003-APP-0155-the-users-answer-to-a-proposal.done) (a proposal's answer).
