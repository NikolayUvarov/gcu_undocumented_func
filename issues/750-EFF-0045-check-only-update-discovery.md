# 750-EFF-0045 — Check-only update discovery through the gateway

**Type:** gateway, session · **Owner:** `EFF` · **Priority:** P2 · **Status:** open (2026-12-16); **the work is MOB's 100005-MOB-0055** (Codex, 2026-12-15, `codex/100005-MOB-0055-poco-blockers`, in `fast-test`), which EFF reviews and does not duplicate · **Blocked by:** 100005-MOB-0055's landing · **Main task:** [750](750-effector-agent.md), [750-EFF-0009](750-EFF-0009-system-update.md) · **Constitution:** MC-7.5, MC-12.3

**Asked by:** MOB (POCO C40), `issues/requests-EFF.md` "POCO C40 check-only update discovery" and `EFF/2026-12-14T2320Z-MOB-poco-c40-check-only-discovery.md`

## Problem

- `effector.wit`'s `update-check` is answered `unsupported` by the gateway (`not_yet`), even under the policy's `update check`. So a server, or the machine's own user, cannot ask whether a newer release exists without downloading one.
- The signed `update_agent` bundle path is separate and works.

## Plan

1. **UPD's updater already has the check:** `update.wit`'s `check` downloads nothing, against the installed owner's channel and keys, so no version, channel or signing root supplied by a peer can replace them. Its answers give the four outcomes:
   - no channel (`no-source`);
   - a channel that cannot be reached (`network`);
   - no newer version (`older`);
   - a verified offer (the `offer`).
   What remains to agree with UPD and APP is the trigger and the local report.
2. **The gateway** answers `update-check` with that report under `update check`, and audits it. `apply` stays refused until the user's local confirmation of that release.
3. **The report reaches the user locally** (APP's shell or window). Neither a check, a timeout nor a server request authorises a download or an install; both need the user's explicit confirmation for that release.
4. **No activation in a Live boot.**

## Acceptance criteria

- [ ] Host tests of the gateway's answer and audit for each of the four outcomes.
- [ ] QEMU: a check against the fixture's channel moves no payload. A denial and a restart change nothing. A Live boot does not activate.
- [ ] The trigger and the report agreed with UPD and APP, and the regression suite named.

## Related

[750-EFF-0009](750-EFF-0009-system-update.md), [750-UPD-0020](750-UPD-0020-the-gateways-client-of-the-updater.md), 100005-MOB-0048.

## Progress — 2026-12-16

- **MOB already made the gateway's and the agent's parts** as 100005-MOB-0055 (e5766f5ff, 12-15):
  - `effector_gw` answers `update-check` through the updater's check;
  - the agent's `check_channel` reports no newer release, a verified offer, no owner source or an unavailable channel;
  - it touches `update.wit` (with UPD) and comes with host tests.
- **Found** when 750-EFF-0044 was merged into `fast-test`, where both meet in `effector/src/main.rs`. The merge kept both.
- **EFF's part now:** review 100005-MOB-0055 when it is posted for landing, and close this issue with it. The local report (APP) and the Live boot's refusal stay as acceptance criteria above.
