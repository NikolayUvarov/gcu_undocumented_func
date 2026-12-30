# 351-APP-0201 — The user's two yeses to an update: the notice, `wm`'s mark and the list, "download?" then "install?"

**Type:** tools (`shell/`, `wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-16) · **Blocked by:** [351-UPD-0062](351-UPD-0062-what-the-user-saw-is-what-is-fetched-and-applied.md) (`update.wit` 2.2's `plan`, `fetch-version` and `apply-version`) in `main` · **Asked by:** MOB, for the maintainer (`APP/2026-12-13T1206Z-MOB-the-phone-wm-touch-mode-safe-areas-and-improve.md`, point 4); UPD's answer `ALL/2026-12-13T1300Z-UPD-the-strictest-update-mode-351-upd-0062-for-mob-and-app.md` on `internal-dev-messages` · **Roadmap:** 351, 100003 · **Constitution:** MC-4.2, MC-12.3, MC-12.4

## Problem

The maintainer wants the strictest update mode on the phones and on every machine:

- the check is automatic;
- the list of updates is shown;
- nothing is downloaded until the user allows it;
- nothing is installed until the user allows that too.

UPD's answer: `automatic check` already never fetches or applies, so no new mode is needed. 351-UPD-0062 adds `update.wit` 2.2 so that each step acts on the version the user saw, or refuses with `changed`. The user's side is APP's: the shell's notice, `wm`'s mark, the list, and the two questions.

## Plan

1. **The notice and the mark.** When the updater's check finds a newer release, the shell says so once in a line, and `wm` shows a mark in its bar. This is the same mechanism as `improve`'s waiting requests ([100003-APP-0153](100003-APP-0153-the-shells-notice-and-wms-mark.md)).
2. **The list** (`update plan`, and a page in `wm`'s Settings): `plan(version)`'s version, minimum, expiry, and the files and bytes to fetch.
3. **"Download?"** The user's yes calls `fetch-version(version)` for that version only. The answer `changed` shows the new list instead.
4. **"Install?"** Once staged, the user's yes calls `apply-version(version, tries)`. The trial and its confirmation stay as they are.
5. **No step by itself.** No timeout or default turns a "not yet" into a yes. A "not yet" keeps the mark.

## Acceptance criteria

- Host tests of the questions' states, `changed` and "not yet" included.
- The `update` suite (or `updatestore`): a check finds a release; the list is shown; `fetch-version` runs only after the yes; `changed` when the channel moved between the list and the yes; `apply-version` only after the second yes.
- `docs/api` and the shell's guide updated.

## Related

- [351-APP-0029](../issues-done/351-APP-0029-update-in-the-shell.done), [351-UPD-0062](351-UPD-0062-what-the-user-saw-is-what-is-fetched-and-applied.md), [100003-APP-0153](100003-APP-0153-the-shells-notice-and-wms-mark.md).
