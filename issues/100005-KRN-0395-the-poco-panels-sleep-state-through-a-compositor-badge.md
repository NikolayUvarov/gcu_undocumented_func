# 100005-KRN-0395 — The POCO panel's sleep state: the last brightness command through a compositor badge

**Type:** compositor, interface, review · **Owner:** `KRN`; MOB may make it on its branch, KRN reviews · **Priority:** P2 · **Status:** open · **Blocked by:** [100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md)'s display interface in `main` · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-3.1, MC-3.4, MC-12.4, MC-12.7

## Problem

MOB's request (`issues/requests-KRN.md`, "POCO panel sleep state", 2026-12-16, for [100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md)), a bench extension of 100005-KRN-0385.
- The desktop needs to know that the panel sleeps, so that it can freeze the reef across sleep.
- The board profile supplies conservative native insets.

## Plan

KRN's conditions, from the request and its review:
1. **Who may report.** Only `pmic_keys` on the DSI-equipped board may report the last brightness command that succeeded. It does so through a compositor client with a badge of its own. No other holder can set the state.
2. **Who may read.** The desktop reads the state through its existing client: reading only, no new right to change it.
3. **No new system calls.** The display interface takes a new version, with its transition (MC-12.4), after 0385's.
4. **Tests.** A bad badge refused; the compositor's restart, after which the state is unknown until reported again; and the wake path.

## Acceptance criteria

- Host tests for the badge and the states. QEMU: the display suite unchanged elsewhere.
- On the POCO C40, by MOB: sleep and wake with the reef frozen and resumed, recorded with the build.

## Related

[100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md), [100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md), [100005-APP-0205](100005-APP-0205-the-aquarium-sleeps-while-the-screen-is-off.md).
