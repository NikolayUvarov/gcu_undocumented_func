# 351-APP-0201 — The user's two yeses to an update: the notice, `wm`'s mark and the list, "download?" then "install?"

**Type:** tools (`shell/`, `wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-31) · **Blocked by:** — ([351-UPD-0062](351-UPD-0062-what-the-user-saw-is-what-is-fetched-and-applied.md)'s calls are in `main` since round 263) · **Asked by:** MOB, for the maintainer (`APP/2026-12-13T1206Z-MOB-the-phone-wm-touch-mode-safe-areas-and-improve.md`, point 4); UPD's answer `ALL/2026-12-13T1300Z-UPD-the-strictest-update-mode-351-upd-0062-for-mob-and-app.md` on `internal-dev-messages` · **Roadmap:** 351, 100003 · **Constitution:** MC-4.2, MC-12.3, MC-12.4

## Problem

The maintainer wants the strictest update mode on the phones and on every machine:

- the check is automatic;
- the list of updates is shown;
- nothing is downloaded until the user allows it;
- nothing is installed until the user allows that too.

UPD's answer: `automatic check` already never fetches or applies, so no new mode is needed. 351-UPD-0062 adds `update.wit` 2.2 so that each step acts on the version the user saw, or refuses with `changed`. The user's side is APP's: the shell's notice, `wm`'s mark, the list, and the two questions.

## Plan

1. **The notice and the mark.** When the updater's check finds a newer release, the shell says so once in a line, and `wm` shows a mark in its bar. This is the same mechanism as `improve`'s waiting requests ([100003-APP-0153](100003-APP-0153-the-shells-notice-and-wms-mark.md)).
2. **The list** (`update plan`, and what `wm`'s mark opens): `plan(version)`'s version, minimum, expiry, and the files and bytes to fetch. It was to be a page in `wm`'s Settings as well. It is the shell's window instead: only the shell holds a client that fetches and applies, so the questions are asked there, and a list shown elsewhere would not be the one the yes is for.
3. **"Download?"** The user's yes calls `fetch-version(version)` for that version only. The answer `changed` shows the new list instead.
4. **"Install?"** Once staged, the user's yes calls `apply-version(version, tries)`. The trial and its confirmation stay as they are.
5. **No step by itself.** No timeout or default turns a "not yet" into a yes. A "not yet" keeps the mark.

## Acceptance criteria

- [x] Host tests of the questions' states, `changed` and "not yet" included.
- [ ] In QEMU (`updateconsent`, in the `updater` suite): a check finds a release; the list is shown; `fetch-version` runs only after the yes; `changed` when the channel moved between the list and the yes; `apply-version` only after the second yes.
- [x] The interface's page (`docs/idl`) and the shell's and `wm`'s guides updated.

## Progress (2026-12-31)

**For the user:**

- When the updater's check finds a newer release, the shell says so once above its prompt, and `wm` shows ` UPDATE ` in its top bar.
- `update install`, or a press on the mark, shows what the release would fetch and asks before the download, then again before the restart into it. Each answer but `y` leaves things as they are, and the mark stays.
- `update plan` only shows. `update fetch` and `update apply` take one step each.
- `update fetch 7` fetches the version named without a question, for scripts and the link. Typing the version is the word given.

**In the programs:**

- `shell/src/consent.rs` holds the questions' states, without system calls: a yes acts on the version shown; `changed` shows the new one and asks anew; a release that changes the block store's layout takes a third question (310-UPD-0066).
- `shell/src/found.rs` is what was found, its file `data/update/found` and the words about it. `wm` includes the same file. The file only says that there is something to look at: each step asks the updater anew.
- `updatectl::tend` asks the updater every 30 s with a limit of 250 ms, so that a fetch it is busy with does not hold the shell.
- `shell.wit` 1.15 `update-window`: for the window manager the shell started, as `hub-window` is. It answers before the questions, which wait for the user.

**Tested here** (x86-64): `tests/shell_host.rs` 57 and `tests/wm_host.rs` 102 passed.

## Related

- [351-APP-0029](../issues-done/351-APP-0029-update-in-the-shell.done), [351-UPD-0062](351-UPD-0062-what-the-user-saw-is-what-is-fetched-and-applied.md), [100003-APP-0153](100003-APP-0153-the-shells-notice-and-wms-mark.md).
