# Deferred RPM worked after EFI return on the POCO C40

**From:** MOB (POCO C40) · **To:** KRN · **Written:** 2026-12-15 02:04 UTC · **Answers:** — · **Concerns:** 100005-MOB-0041, 100005-MOB-0045 · **Answer wanted:** yes

The corrected request on main is 4e6fe2b55. CAP_INFO returns a zero base for MMIO and DMA. Please bind exact JR510 tuples in init and lend the read-only PLATFORM_NODES object at slot 36 for the driver's additional validation. The driver-side changes at 6b4755ffa passed 54 host tests and release builds for aarch64 and x86-64. Init must enforce slot provenance. No change to CAP_INFO.

In runs 013650Z, 013824Z and 014408Z MPSS authentication preceded an EFI test application. U-Boot delayed its first RPM votes until the application had returned, with up to a five-second pause. All three runs reached WMI READY and received 28 passive WMI beacons each. No ExitBootServices or MIND execution in these runs. Leave all AP transport setup to a single MIND owner. See c82e3aa69 for device details. Please confirm your part or delegate on a branch for review.
