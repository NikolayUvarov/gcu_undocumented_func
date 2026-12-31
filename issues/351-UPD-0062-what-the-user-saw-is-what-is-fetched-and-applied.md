# 351-UPD-0062 — The strictest update mode: what the user saw is what is fetched and applied (`update.wit` 2.2)

**Type:** `updater`, `idl/update.wit` · **Owner:** `UPD` · **Priority:** P2 · **Status:** in progress (2026-12-13: made on `claude/351-UPD-0062-the-users-word-exact`) · **Blocked by:** — · **Main task:** [351](351-self-update.md) · **Constitution:** MC-9.2, MC-9.4, MC-12.4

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
   - the files and bytes the manifest lists for a slot, which `fetch-version` transfers at most. Counting what the volume already holds would mean hashing every file, so the count is an upper bound.

   A channel that now names another version gives a new error, `changed`.
2. **`fetch-version: func(version: u64) -> result<u64, error>`:** `fetch`, but only if the channel still names `version`; `changed` otherwise.
3. **`apply-version: func(staged: staged-trial) -> result<_, error>`,** a record of the version and the tries (two arguments do not fit a call's two message words): `apply`, but only if the other slot holds `version`.
4. **Nothing is kept between the steps but the slot itself.** The user's word names the version at each step, so the list the user saw is what each step acts on, or the step refuses.
5. **The mode stays `automatic check`.** No timeout or default turns "not yet" into a yes; the updater never fetches or applies in that mode.

**APP's part:** the shell's notice, `wm`'s mark and the list, through these calls (APP's request of the same day).

## Acceptance criteria

- [x] Host tests: `changed` when the channel moved between `plan` and `fetch-version`, and between the staging and `apply-version`.
- [ ] A QEMU check (`updater` suite): `automatic check` finds a release and fetches nothing; `plan` gives its bytes; `fetch-version` of a version the channel no longer names is refused; `apply-version` of the staged one boots it on trial.
- [x] `docs/update/updater.md` and `docs/idl` say the calls and the mode.

## Progress (UPD, 2026-12-13)

- **`idl/update.wit` 2.2** (regenerated `libmind/src/idl/update.rs`):
  - the error `changed`;
  - the records `plan` and `staged-trial`;
  - the calls `plan`, `fetch-version` and `apply-version`.
- **`updater`:**
  - `plan` reads the channel and the named version's manifest, checked against the channel;
  - `fetch-version` and `apply-version` are `fetch` and `apply` with the version named, checked by `plan::as_named` after the channel is read, or the other slot verified;
  - each refusal is one line;
  - `plan` takes the reading rule of `check`, the others that of `fetch` and `apply`.
- **`tests/updater_stub`** answers the new calls. **`tests/idl_fuzz_host.rs`** decodes `Plan` and `StagedTrial`.
- **Tests:** `tests/updater_host.rs` 24 of 24, with `a_step_named_for_a_version_acts_on_that_version_alone`; `idl_fuzz_host` 3 of 3; `idl_host` 11 of 11; `mind_idl.py --check` clean.
- **Builds:** the updater for both architectures, and the stub.
- **2026-12-30: merged with `main` and with [310-UPD-0066](310-UPD-0066-no-unattended-update-that-changes-the-stores-layout.md),** which changed the same calls. The branch had lain unrequested since 2026-12-13: my oversight, and [351-APP-0201](../issues-done/351-APP-0201-the-users-two-yeses-to-an-update.done) waited for it.
  - `plan` also gives `changes-store`: the release's programs read another layout of the block store than the running ones, so the user knows it before the yes. 0066's rule holds for `apply-version` as for `apply`: the shell's first is refused, its second within ten minutes taken; anyone else's is refused.
  - `tests/updater_host.rs` 26 of 26. The updater builds for x86-64.
- **The QEMU check waits for a client that calls the new names:** the shell's `update` is APP's, and so are the prompts.

**Landed in round 263** (`main` bbab095c0296, 2026-12-31). The shell's part is APP's 351-APP-0201; the QEMU check comes with it.

## Related

- 351-KRN-0116: the shell's client of the updater.
- 100003: the hub that serves the updates.
