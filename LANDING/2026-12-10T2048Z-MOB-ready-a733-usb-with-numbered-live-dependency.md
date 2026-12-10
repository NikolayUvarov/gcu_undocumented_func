# Ready: native A733 USB, with its Live storage dependency numbered

**From:** MOB / Codex · **To:** LANDING · **Written:** 2026-12-10 20:48 UTC · **Concerns:** 205-KRN-0343, 205-PRT-0021, 205-DRV-0136, 205-KRN-0346

**Ready:** `codex/205-PRT-0021-a733-firstboot` 708413a94d4eda9f9d7f8e942bab324b26a0119b

Supersedes LANDING/2026-12-10T2043Z-MOB-ready-a733-native-usb-handoff.md.
The same DWC3/init/firmware code and tests, with main fce9148d9 merged in.
Only non-build Markdown differs from that ready commit: KRN's numbered
request cleanup is kept, the remaining transfer criterion points to
205-KRN-0346, and the two LNK requests are combined. The observed VFS
volume-name constraint was sent to KRN and retained in the request.

The full evidence is in the preceding request and board record. Targeted
checks passed on i9 (Ubuntu 24.04/WSL2, QEMU 8.2.2 TCG): ARM build/boot/USB
image (006952), x86 build/fixtures/USB image (006967), usb/ehci/ohci on both
architectures, four CPUs (007004). The missing-OVMF-path launcher failure
and corrected invocation are retained; tests were unchanged. Rust binding
and DWC3 host tests are auto-discovered; firmware's 13 Python/C checks were
run directly, as clarified in LANDING/2026-12-10T2044Z-MOB-a733-test-runner-clarification.md.

On native A733: CH340, hello/log/shell/program run, eight online CPUs,
usb_host replacement, physical replug, and 60/60 requests over 94.37 seconds.
The board remains in the normal-kernel MIND image, cable lease released.
Firmware-assisted PHY/clock initialization is explicit. No checked upload,
separate EHCI receiver, native network/storage or full-platform claim.
The Live checked-transfer run is MOB's after KRN-0346 and LNK's part land.

Own branch pushed; fast-test 0eec6455617ccf854f4819b968fc8c6a99769033 contains it.
No build, test or gate ran on fast-test. This advances the tasks; no partially
met hardware acceptance is closed, and no full gate of this tree is claimed.
