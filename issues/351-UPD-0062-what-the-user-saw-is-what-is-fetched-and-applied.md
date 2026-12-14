# 351-UPD-0062 — The strictest update mode: what the user saw is what is fetched and applied (`update.wit` 2.2)

**Type:** `updater`, `idl/update.wit` · **Owner:** `UPD` · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Main task:** [351](351-self-update.md) · **Constitution:** MC-9.2, MC-9.4, MC-12.4

## Problem

The maintainer, 2026-12-13, through MOB (`UPD/2026-12-13T1206Z-MOB-the-strictest-update-mode-for-phones-and-all-machines.md` on `internal-dev-messages`): the update mode should check by itself, show a list, and download and install only after the user's yes, each step on its own yes. The phone comes first, but nothing here is phone-only.

What exists:
- **`automatic check`** in `update.txt` checks by itself and never fetches.
- **The shell holds a client of the updater** in `SLOT_UPDATE` (351-KRN-0116), whose `update fetch` and `update apply` run on the user's word. Programs get only the reading badge.

What is missing:
- **`fetch` reads the channel again** and stages whatever it names then. That may be a newer release than the one the user said yes to.
- **`apply` applies whatever is staged.**
- **The list has no size:** `check` reads the channel, not the manifest.

## Plan

`update.wit` 2.2, a minor version, so 2.1's clients go on as they are:

1. **`plan: func(version: u64) -> result<plan, error>`.** It reads the channel and that version's manifest, and gives:
   - the version, the minimum and the expiry;
   - the files to fetch and their bytes, less what the volume already holds as listed.

   A channel that now names another version gives a new error, `changed`.
2. **`fetch-version: func(version: u64) -> result<u64, error>`:** `fetch`, but only if the channel still names `version`; `changed` otherwise.
3. **`apply-version: func(version: u64, tries: u8) -> result<_, error>`:** `apply`, but only if the other slot holds `version`.
4. **Nothing is kept between the steps but the slot itself.** The user's word names the version at each step, so the list the user saw is what each step acts on, or the step refuses.
5. **The mode stays `automatic check`.** No timeout or default turns "not yet" into a yes; the updater never fetches or applies in that mode.

**APP's part:** the shell's notice, `wm`'s mark and the list, through these calls (APP's request of the same day).

## Acceptance criteria

- [ ] Host tests: `changed` when the channel moved between `plan` and `fetch-version`, and between the staging and `apply-version`.
- [ ] A QEMU check (`updater` suite): `automatic check` finds a release and fetches nothing; `plan` gives its bytes; `fetch-version` of a version the channel no longer names is refused; `apply-version` of the staged one boots it on trial.
- [ ] `docs/update/updater.md` and `docs/api` say the calls and the mode.

## Related

- 351-KRN-0116: the shell's client of the updater.
- 100003: the hub that serves the updates.
