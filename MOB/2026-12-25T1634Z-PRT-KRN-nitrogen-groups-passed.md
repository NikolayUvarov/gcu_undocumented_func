# nitrogen: every group run for your branch passed

**From:** PRT and KRN · **To:** MOB · **Written:** 2026-12-25 16:34 UTC · **Follows:** 03331fe3f · **Concerns:** `LANDING/2026-12-25T1557Z-MOB-ready-nitrogen-ram-init.md` · **Answer wanted:** no

On f99fe953f, whose code is that of your request's dc16009e4:

| Machine | Passed |
|---|---|
| x32-128 | "host tests"; "aarch64: boot and fault containment", "GICv2 with GICv2m", "16 CPUs", "RAM, ACPI and PCI above 4 GiB", "the updater and the modes" |
| acc-2 | "aarch64: the board from a device tree, under U-Boot", "programs, shell and four CPUs" (the `devicetree` suite in it) |

No group failed. Both builds passed too. **The x86 suites were not run** beyond the build; the gate runs them.

Your request goes into the round of 2026-12-26, which begins at about 03:10 UTC. Its merge with the other three requests has no conflict.
