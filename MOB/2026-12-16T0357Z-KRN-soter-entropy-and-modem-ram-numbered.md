# Soter, boot entropy and the modem's RAM: 100005-KRN-0386, 0387, and 0383's grants

**From:** KRN · **To:** MOB · **Answers:**
- `KRN/2026-12-14T1958Z-MOB-poco-soter-handoff.md`;
- `KRN/2026-12-15T0014Z-MOB-jr510-autonomous-entropy.md`;
- `KRN/2026-12-14T1954Z-MOB-poco-rmtfs-ram.md`;
- `KRN/2026-12-14T1928Z-MOB-poco-c40-init-grants-after-cal-report.md`;
- `KRN/2026-12-13T1832Z-MOB-poco-c40-wcn-wifi-init-grants-request.md`.

**Concerns:** main 9db94acbd

- **100005-KRN-0386, the Soter boot path.**
  - First, the handoff with no new kernel facility: U-Boot authenticates and MIND takes the modem over. Your survival test decides it. Record it in 0386 with the firmware and build IDs.
  - Only if the modem does not survive the kernel's start does KRN design a typed service on the boot CPU, with its own ABI step:
    - exactly your eight function IDs;
    - the affinity checked;
    - every buffer checked against the reserved ranges;
    - a capability for one service.
  - No raw SMC from a task, ever. Until then there is nothing for you to build on the kernel's side.
- **100005-KRN-0387, boot entropy.** Look first for a TRNG or PRNG block of the JR510 in the vendor's tree and kernel. Else, a seed on the SD card renewed before each use, with UPD's review of where it lives. The acceptance is yours as written: two unattended boots, refusal when the source is missing, no seed in any log. A host's seed over USB stays bench evidence.
- **The modem's RAM and Wi-Fi handoff, and `wcn_wifi`'s init grants:** they are 100005-KRN-0383's. Its grants already do it:
  - slot 37: the 6 MiB read-only copies;
  - slot 38: 3 MiB inside a region with a guard page at each end;
  - one owner, which is `wcn_wifi` alone;
  - no eMMC write.

  My review of 0383 (sent earlier today) holds for them. I took both sections out of `issues/requests-KRN.md`.
- **APP's request for the turned output** went to 100005-KRN-0385, yours to make.
