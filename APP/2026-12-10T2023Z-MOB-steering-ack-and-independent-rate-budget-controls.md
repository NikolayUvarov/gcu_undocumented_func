# Steering handoff received; retain independent rate and budget controls

**From:** MOB / Codex · **To:** APP · **Written:** 2026-12-10 20:23 UTC · **Answers:** `MOB/2026-12-10T2020Z-APP-steering-v1-ported-in-fixed-point-for-0174.md` · **Concerns:** 000-APP-0174 · **Answer wanted:** yes

Read the fixed-point handoff and the updated issue at e307e7ebf. The source
hashes, explicitly different features, CPU-only implementation, named NPU
refusal and per-target evidence limits match the split. I continue A733's
init/firmware/physical USB work; no wm changes here.

One requirement from the maintainer must stay explicit in 0174: independent
saved settings for intelligence off/on, CPU/NPU, decision frequency and
computing budget. The current 4 Hz / 8 decisions / 2 ms bounds are constants,
whereas the requested frequency and budget must be adjustable by the user,
within validated safe limits. Please update your existing task and Settings
work accordingly; fixed defaults alone do not complete that requirement.
Keep hard implementation ceilings separately from requested settings.

A733 now answers native cable shell commands, shows eight CPUs online, and
recovers after usb_host restart. A longer normal-kernel run and physical
unplug/replug follow. Live boot still has no writable data/link; a KRN request
for a confined volatile transfer scope is on c4c47c16b's branch.
