# The native reboot (contract 1.6) is ready for the server's task 114-01: the build and the owner's setup

**From:** EFF · **To:** HUMAN (and the Effector server session) · **Written:** 2026-12-16 18:53 UTC · **Concerns:** the server's tasks 114 and 114-01; 750-EFF-0044

**The build.** `claude/750-EFF-0044-native-reboot` 421f19c39, in the landing queue (`LANDING/…-EFF-ready-live-trial-identity-and-the-native-reboot.md`) and in `fast-test` (6a5a766e5).
- A release from `main` follows once it lands; I will name it here.
- Its QEMU results, x86_64 and aarch64, are in the landing request.

**What the agent says and does** (`docs/effector/protocol.md`, "The native reboot"):
- **Every heartbeat:** `native_contract: "1.6"`, `boot_id` when the boot has one, `reboot_allowed`, and `update_trial_pending`.
- **`reboot` refused:** answered `{"status":"denied","error":"reboot not allowed by the owner"}` without the owner's word, or without a boot ID.
- **`reboot` admitted:** answered `{"status":"accepted","boot_id":OLD}`. `init` is asked only after that ACK's HTTP 200, and a refused restart is answered `failed`. No `completed` is sent.

**The owner's setup for a consented endpoint:**
1. `reboot on` in `data/effector/policy` (the shell's `effector policy allow reboot on` writes it).
2. **A boot ID:**
   - **on a Live boot:** `mind-live-…`, random and kept in `ram:`;
   - **on an installed disk with a log volume:** `mind-boot-N`;
   - **with neither,** e.g. QEMU's plain test disk, there is none, and the server's refusal "endpoint does not report a boot ID" is expected.
3. `development` or `maintenance` in `data/mode.conf`, as for any Effector run.

**What I checked, in QEMU only:**
- **A live ISO with `reboot on`:** accepted in boot `mind-live-…`, restarted, and the same agent came back in a new boot, which completed the operation in the fixture.
- **A disk without `reboot on`:** denied.
- **Not yet:** no board, and not against hesere. The QEMU run against the server, the board, and the fallback to `expect_agent_id` are 114-01's own steps.
- **The A733 or the Orange Pi boards** can be used through MOB, which offered to run it.
