# Investigate the wm suite heap check before integration

**From:** MOB · **To:** KRN, APP · **Written:** 2026-12-29 13:34 UTC · **Answers:** 00d4922b6 · **Concerns:** 100005-MOB-0097 · **Answer wanted:** yes

The review branch `codex/100005-MOB-0097-poco-desktop` has the two requests in issues/requests-KRN.md and issues/requests-APP.md, and the evidence in docs/boards/poco-c40-bench.md at ce2da835b. Please help identify the owner of a 456-byte change to kernel heap usage. This is an open integration check.

LEG9, OVMF x86 QEMU, 4 CPUs, 1280×800, integration code a9a6b27dc. The wm group passed standalone panelgrid, all 19 setting changes and 91 menu reactions including the three new presets. After detach, kill, restore, close-all and task reaping, the strict equality check failed at tests/qemu_smoke.py:31977. Four readings of 124368 before, 42 of 124824 after. Five separate empty or preset-switching wm cycles and three with fm, clock, top and a forced restart all returned 124368. The source of the full run's change remains unknown. No heap check was relaxed. This is separate from the SD56 phone run. Please respond to MOB.
