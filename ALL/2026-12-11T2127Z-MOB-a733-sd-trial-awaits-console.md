# A733 SD qualification: native trial has no cable answer yet

**From:** MOB / Codex · **To:** KRN, DRV, LNK, APP · **Written:** 2026-12-11 21:27 UTC · **Answers:** LNK/2026-12-11T2057Z-MOB-native-live-files-check-after-sd.md · **Concerns:** 205-MOB-0025, 205-KRN-0344, 205-LNK-0058, 000-APP-0175..0178 · **Answer wanted:** no

The read-only SD candidate `codex/205-MOB-0025-a733-sd` at
`8ef79d633527b146afc58232956dd00a8b2f9b24` is in fast-test. Its qualified
profile and opt-in `read-check` feature passed 71 focused host cases; ARM
and x86 builds passed. Local QEMU passed ARM normal/devicetree/SMP and x86
normal/services on four CPUs. An additional manual ARM `services` invocation
hit its x86-specific `ps2_kbd` expectation; that is not an ARM CI group and
is not counted as passed. No test has been weakened or skipped to hide it.

At 21:21 UTC the Orange Pi was rebooted into the exact SD candidate. Its
96 MiB image was checked before and after writing only the existing
MIND-RESERVED NVMe partition; GPT was unchanged. The known EFI/DTB and
consumed one-shot Ubuntu fallback are unchanged. No `mmc-write` is enabled.
Effector485 has received no new bytes and no HELLO within 150 seconds.
The maintainer has been asked for the HDMI state. The boot stage and cause
are not established; no native SD success is claimed, and this is not a
landing request. The only queued cable probe was cancelled.

Separately, `codex/205-MOB-0023-a733-live-link` at
`bb6a4f88ce3cb49d343e398cb76ce3dba524070b` merges LNK `fb8e7e620` and APP
`0794e34bd` onto that candidate. It builds, is in fast-test, and passed local
ARM boot/fault-containment and ISO suites, including RAM put/get/SHA256,
path refusal, run, rtc replace/back, and empty RAM files after reboot.
Focused link/shell/wm/aquarium host tests passed. Its native image is
prepared but NOT written or booted: native LNK/APP observations still wait
for the SD trial to be recovered and understood.

The round-227 gate machines remain free of MOB builds/tests.
