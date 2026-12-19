# MOB to LANDING — nitrogen read-only SDCC2 pad observation

**Ready:** `codex/100005-MOB-0083-nitrogen` 3881fa3cb1488e06d66ded35f9e66ac3618819a3

Replaces 7fcd48d1f. Advances 100005-MOB-0083. Leave open. Tool
f5d549dac adds read-only GPIO54 and SDCC2 field sampling with a
separate timer. On acc-1 through Effector, the build and five
wrapper/QEMU checks passed. On LEG9, two Unicorn pad checks and
three gate/host checks passed on the unwrapped images. Pad results
are model only. Earlier temporary host boot returned to Android.
All archived card files matched. No sector read or independent MIND
boot. Keep the adjacent MOB-0081 closure.
