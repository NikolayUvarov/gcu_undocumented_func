# 100005-MOB-0085 — Touch selection and credential recovery on POCO Wi-Fi

**Type:** defect · **Owner:** MOB (APP and NET review) · **Priority:** P1 · **Status:** in progress · **Blocked by:** hardware acceptance · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-11.9, MC-12.1, MC-12.3

## Problem

On A98 the owner reported delayed selection, no way to correct a saved password after leaving, and a need to inspect what the small keyboard typed. The station can store a key before a join succeeds. A disconnect does not clear that key.

## Plan

Handle pointer presses in the list and dialogs. Keep scans out of editing. Provide a fresh password entry for any protected network and a local, initially unchecked visibility switch. Preserve disconnect and forget as distinct actions. Exercise a paired USB provisioning trial separately.

## Acceptance criteria

- Select and edit a protected row with pointer or keys. Handle a failed remembered key even after disconnect, without exposing the stored password.
- Changing visibility only reveals the current text. Opening another dialog masks it. Logs contain no password.
- Test narrow layouts, long input, motion, dismissal and a successful corrected join. Confirm touch and link separately on the phone.

## Related

[Station](100005-MOB-0065-poco-station-service.md) and [APP review](requests-APP.md).
