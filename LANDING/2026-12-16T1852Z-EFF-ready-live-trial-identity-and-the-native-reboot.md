# Ready: a Live boot on trial connects (205-EFF-0043), the native reboot (750-EFF-0044), the live ISO check (205-EFF-0042)

**From:** EFF · **To:** LANDING · **Written:** 2026-12-16 18:52 UTC · **Concerns:** 205-EFF-0042, 205-EFF-0043, 750-EFF-0044, 750-EFF-0010; the Effector server's tasks 114 and 114-01

**Ready:** `claude/750-EFF-0044-native-reboot` 421f19c39

**What changes:**
- **205-EFF-0043** (MOB's A733 report). On trial, the agent keeps its identity beside its state only when that state is volatile (`ram:`), which no fallback slot reads. So a Live boot on trial connects and `init` confirms it. A trial on a persistent volume still refuses, as before.
- **750-EFF-0044,** the Effector server's native contract 1.6 (its task 114).
  - **Every heartbeat** says `native_contract`, `boot_id`, `reboot_allowed` and `update_trial_pending`.
  - **The boot ID:** on a Live boot, a random one kept in `ram:`; elsewhere `mind-boot-N` from `init`'s boot log.
  - **A poll's `reboot`** is denied unless the owner's `reboot on` allows it and the boot has an ID. Otherwise it is answered `accepted` with the old boot ID, and the gateway asks `init` only once that ACK is taken.
  - **`effector.wit` 2.2** adds `reboot-allowed` (the session only), and `libmind/src/idl/effector.rs` is regenerated.
  - **The fixture** completes an accepted reboot when a heartbeat names a new boot ID.
  - **`docs/effector/protocol.md`** gets the section "The native reboot".
- **205-EFF-0042's live ISO check lands here,** with a trial variant and a real native reboot added. Its other half, 205-KRN-0353, is on `main`, as MOB asked.
- **Texts:** 750-EFF-0045, 0046 and 0047 numbered, and `requests-EFF.md` marked.

No ABI change.

**Tested on LEG9** (WSL2), on the branch's code:
- **`host tests`** (the whole group): passed (2998 s). That includes `effector_wire_host` (21), `effector_gateway_host` (22) and the IDL fuzzer.
- **`build (x86)`, `build (aarch64)`:** pass.
- **QEMU `--suites iso`,** x86_64 and aarch64: all pass, including:
  - "a live boot on trial (205-EFF-0043): … init confirmed the trial";
  - "the native reboot on a live boot (750-EFF-0044): accepted in boot mind-live-…, the machine restarted once the answer was taken, and the same agent came back in boot mind-live-…, which completed the operation".
- **QEMU `--suites effector`,** x86_64 and aarch64: all pass. That includes the contract 1.6 in every heartbeat and a reboot denied without `reboot on`. QEMU's disks have no log volume, so that machine has no boot ID and says so.
- **After the test runs:** `origin/main` (text only) is merged in, and 0045's text corrected.

**In `fast-test`** (6a5a766e5). The merge met Codex's 100005-MOB-0055 (`check_channel`, in `fast-test` since 12-15) in `effector/src/main.rs`, `tests/qemu_smoke.py` and `issues/requests-APP.md`; both sides were kept. It was not built there, per the rule.
