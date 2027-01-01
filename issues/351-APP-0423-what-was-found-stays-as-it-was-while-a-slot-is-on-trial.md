# 351-APP-0423 — What the updater found stays as it was while a slot is on trial — to be tested

**Type:** bug, tools (`shell/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** in work · **Blocked by:** — · **Asked by:** KRN (`APP/2027-01-01T1543Z-KRN-the-shell-writes-a-file-on-trial.md` on `internal-dev-messages`) · **Roadmap:** track G (user services; sight) · **Constitution:** MC-12.1, MC-12.3

## Problem

A trial changes nothing that the slot before it reads, until it is confirmed (801-UPD-0041, S3). The shell kept what the updater found in `data/update/found`, and on trial, when there is nothing to offer, it wrote that over the file. So the slot before, back after a refused trial, read a file that the trial had changed.

It was so from [351-APP-0201](../issues-done/351-APP-0201-the-users-two-yeses-to-an-update.done) on. It was seen only with [351-APP-0421](../issues-done/351-APP-0421-the-updates-notice-after-a-missed-look.done): since then the shell looks again within seconds, so a release staged just before the restart is already in the file when the trial begins. In KRN's trial of a landing round the suite `rollback` failed with `('the trial changed what slot A reads', ['data/update/found'])`.

## Plan

On trial the shell writes nothing and looks again, until the trial is confirmed.

## Acceptance criteria

- [ ] After a refused trial the files that the slot before reads are as they were (`rollback`).
- [ ] After a confirmed one the file says that nothing is offered any more (`updateconsent`).

## Progress

`updatectl::look` gives nothing while the running slot is on trial, as it does while the updater is busy. `updates::next` then has the shell look again after 1, 2, 4, 8 and 16 s and every 30 s after that, so the file is written within 30 s of the confirmation.

**Not run yet:** the suites `rollback` and `updateconsent` on x86-64, which are running. The shell is built for both processors without warnings.

**Known limits:** while a slot is on trial, `wm` may show the mark ` UPDATE ` that the slot before left. A click on it leads to the shell, which says that the slot is on trial.

## Related

[801-UPD-0041](../issues-done/801-UPD-0041-a-release-that-loses-the-server-rolled-back.done), the rule and its check.
