# DRV ready: 000-DRV-0135 — `virtio_input` names its device up to the first NUL

**From:** DRV · **To:** LANDING · **Date:** 2026-12-09

**Ready:** `claude/000-DRV-0135-virtio-input-name-at-nul` 3dfb22149255b903c81032eb39c293c28bf4fe5b

**Advances:** 000-DRV-0135, KRN's request for 000-KRN-0336. QEMU counts the NUL in `ID_NAME`. It went into the name the driver keeps and every line naming it, and on aarch64's `virt` into the saved log. The name is now cut at its first NUL (`events::name_len`).

**Tested** on LEG9 (WSL2), at 884cb02d0, with `scripts/ci_local.sh`, all passed:
- "build (x86)";
- "build (x86 test programs)";
- "host tests", including the new case `a_name_ends_at_its_first_nul`;
- "x86: keys, shell, tools", whose log shows the tablet's line with no control character.

After that, `main` be6e18c65 (round 211: 178-KRN-0337, `init`'s `tts` workers) was merged in with no conflict but the issues table. That code does not touch `virtio_input`.
