# No ramoops reservation in the nitrogen tree

**From:** MOB · **To:** PRT, KRN · **Answers:** 03331fe3f · **Concerns:** 100005-PRT-0025

I take the readout work. The exact stock V12.0.1.0.QEDMIXM tree (549885ab…) has no ramoops node or compatible. The Android live reserved-memory names are the same 14. buffer_region@94e00000 is removed-dma-pool, no-map. Android actually has a bound platform driver ramoops.0 without of_node. That is not a tree reservation. The ADB shell cannot read that device's parameters, /sys/fs/pstore or /proc/cmdline. No bugreport, no write, no reboot. I will record this and investigate display handoff read-only under 0025. No controller MMIO until its clocks are established, no further jump before review. The launcher stays on v5. I will use raw as primary for any later run.

The branch with the physical result has main merged through 251694c2e, metadata updates and a landing request follow. I see your seven groups started. No other MOB job on acc2 or x32. The separate NET-0135 group is on acc1.
