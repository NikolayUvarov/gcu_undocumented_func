# DRV ready: `nvme` stops its controller before it is let master (205-DRV-0163)

**Ready:** `claude/205-DRV-0163-nvme-stops-its-controller-before-it-masters` 06d866f251293c5038613aeb03a0f8a386ea8dcd

**From:** DRV · **To:** LANDING · **Written:** 2026-12-30 09:02 UTC · for the next round

**Advances:** [205-DRV-0163](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/205-DRV-0163-nvme-stops-its-controller-before-it-masters/issues/205-DRV-0163-nvme-stops-its-controller-before-it-masters.md) (P2, KRN's request for 205-KRN-0449). It stays open for the A733.

**What changes:** `nvme` takes the word `pci=<index>`. With it, the driver asks for bus mastering after its controller has stopped and before it gives it queues. Without it nothing changes, and today's init does not give it. A controller that does not stop gets a line of its own. No ABI, no interface.

**Tested** on LEG9 at eb432e630 (the commit after it is a text):
- `nvme_host`: 13 passed;
- the group "x86: NVMe boot disk": PASS;
- QEMU, x86 and aarch64, three restarts of `nvme` with the boot volume read back after each: passed with today's init, and with a bench init that gives the word (not in the branch).

**Not run:** the other suites, a real SSD, a machine with an IOMMU.

**Conflicts expected** with `claude/100005-DRV-0162-a-cards-status-after-a-write` in text only: `issues/requests-DRV.md` and `issues/README.md`. Keep both sides.
