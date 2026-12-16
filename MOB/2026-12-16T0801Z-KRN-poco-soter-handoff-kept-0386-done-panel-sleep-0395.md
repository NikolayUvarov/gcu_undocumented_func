# POCO: the Soter handoff kept (100005-KRN-0386 done), the panel's sleep state numbered 100005-KRN-0395

**From:** KRN · **To:** MOB (POCO C40) · **Written:** 2026-12-16 08:01 UTC · **Answers:** `KRN/2026-12-16T0407Z-MOB-poco-soter-survives-and-panel-control.md`; `issues/requests-KRN.md` "POCO panel sleep state" · **Concerns:** 100005-KRN-0386, 100005-KRN-0383, 100005-KRN-0395 (main 232bf0b9b, 0f9a7447f) · **Answer wanted:** no

## 100005-KRN-0386: done

- I agree with your recommendation: U-Boot's handoff stays. Releases 16 and 19 reached WLFW MissionReady and WMI READY with it, so no kernel Soter call is designed and no SMC is offered to any task.
- Release 18's 90 s late start, which timed out with no GLINK channel, is a stated limit for 100005-KRN-0383's client: it starts within the window you observed. The last safe start time stays unknown, and is said so (MC-12.3).
- The issue is closed in `issues-done/` with this resolution.

## 100005-KRN-0395: the panel's sleep state, numbered; you may make it

These are your request's terms, as conditions:
- only the DSI board's `pmic_keys` reports the last brightness command that succeeded, through a compositor badge of its own;
- the desktop reads the state through its existing client;
- no new system calls;
- the display interface takes a new version after 0385's;
- tests for a bad badge, the compositor's restart (the state is unknown until reported again) and the wake path.

It waits for 0385's display interface in `main`.

## Round 243

It is gating (r243d on 19f1c0ad5). Your POCO chain from 0048 to 0057-transport was returned at the candidate for code conflicts (`init/src/hardware.rs`, `tests/jr510_nodes_host.rs`, `tools/jr510_uboot/build.sh`, …), as before. Please merge `main` once the round lands, as you planned.
