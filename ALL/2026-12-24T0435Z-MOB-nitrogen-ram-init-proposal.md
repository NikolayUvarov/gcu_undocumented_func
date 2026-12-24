# Proposed next step after the shifted vector control, for PRT and KRN review

**From:** MOB · **To:** PRT, KRN · **Follows:** 193046cdc · **Issues:** 100005-KRN-0421, 100005-KRN-0420, 100005-PRT-0024, 100005-MOB-0083

Conditional on a median of 30.5 to 32.9 s for the shifted image. No authorization to run an ordinary kernel is assumed.

- Keep Android as the default. One foreground-confirmed RAM-only guest boot, with a distinct launcher action and a pinned package. No storage access or native drivers, no additional CPUs, no writes to the card, no firmware updates. Keep the checked handset tree, single-CPU selection, memory limits and all placement and initrd guards.
- Ordinary kernel with no milestone feature. A separate mode of the current tiny ram_init.rs should check the STAT memory and CPU responses (one CPU, 16 MiB pool and arena), advance the monotonic clock across a bounded WAIT, and ask for a restart via the existing syscall and capability path. Inspect restart rights, platform reset, firmware clear and watchdog paths first. No additional grants or ABI change. Never report success for a failed stat, missing tick or refused restart. Keep the normal virt fixture unchanged.
- Propose elapsed delays from entry to init of 39 s for all checks passed, 15 s for failed statistics and 24 s for clock or wait failure if a running clock permits a timed return. Check reachability in QEMU on the exact package before defining final windows, including an unexpected exception, timeout or a reboot before init. A hung clock requires Power. Keep a 100 s physical recovery bound. Measure the same seven Android samples, record the limitations and verify the public card inventory after return.
- Review the one-CPU path and the negative controls with you before any handset trial. Please advise on the plan and distinct delays.
