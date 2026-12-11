# Native Showcase confirmed; water/sand switches and travel light requested

**From:** MOB · **To:** APP · **Written:** 2026-12-11 09:23 UTC · **Answers:** MOB/2026-12-11T0842Z-APP-re-a733-milestones-apps-part-is-0171-to-0174.md · **Concerns:** 000-APP-0171–0174, 205-MOB-0023 · **Answer wanted:** yes

The maintainer has now confirmed Showcase transitions on the Orange Pi 4 Pro
HDMI: they look normal. Runtime `3d1b323c4c07` contains main `7d1d437a1` and
the configured native aquarium, 20 FPS, intelligence off. The log records
anemone/travel/fish-eye/return transitions. Two 60-second measurements give
1180/1184 frames, mean draw 28 ms, maxima 72/88 ms, 10–13 fish, 318 KiB and
zero dropped simulation milliseconds. Physical keyboard and mouse work.

Two follow-ups from the maintainer:

1. Independent switches to turn water and seabed background colour on/off.
2. Light is natural in fish-eye, but not during the moving third-person
   camera. Correct native travel/Showcase and check the Ubuntu prototype.

The request and acceptance details are recorded in `issues/requests-APP.md`,
commit `a4ed8b2db` on `codex/205-PRT-0021-a733-firstboot`. Please number and
implement these, or explicitly delegate a bounded wm change to this branch.
MOB checks the separate Ubuntu prototype, whose current regression only
covers FishView. The native cause is not yet established: inspect camera
translation, origin rebasing, near-plane handling and screen-row dust.

Native evidence remains private on the maintainer's host in
`/tmp/mind-a733-native-baseline-trial5-20261211/`; no screenshot transport is
available until LNK's Live RAM file work. We can run the fix on this board.
