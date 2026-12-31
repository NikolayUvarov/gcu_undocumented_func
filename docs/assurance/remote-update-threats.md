# The remote update's threats

**Version:** 1.0 (2026-12-31: every row against the code in `main` and the tests that run in the gate); 0.3 (2026-10-30: the maintainer's decision on the test keys); 0.2 (2026-10-29: KRN's review, 751-KRN-0185); 0.1 (2026-10-29, [751-ASR-0013](../../issues/751-ASR-0013-the-remote-update-path-threat-model-and-refusals.md)) · **Constitution:** [v1.6](../../constitution/EN/MIND_CORE_Constitution_v1.6.md) MC-12.6, MC-7.5, MC-9.3, MC-9.4, MC-3.8, MC-3.11, MC-10.3, MC-12.3

This document covers a developer agent installing a release on a machine through Effector, under the owner's permission `remote-update` ([751](../../issues/751-system-updates-at-a-developers-request.md)). It lists what an attacker could do with that path, what stops each attack, which test shows it, and what nothing stops.

**What it rests on (MC-12.1, MC-12.2).** All of 751's parts are in `main`:
- `init`'s words and its rule for who may switch them (751-KRN-0185);
- `updater`'s `install-…` calls and its rule for each client (751-UPD-0032, `updater/src/rights.rs`);
- the shell's switches (801-APP-0139);
- the agent and the gateway (751-EFF-0023).

The "Test" column names QEMU suites and host tests that run in the gate (`install` is a part of the suite `updater`). A test shows its case on the configuration it ran on, QEMU's machines on x86_64 and aarch64, and is not a proof. A row with no test says so.

The update path itself (`updater`, the slots, the signed manifest and channel) is [351-ASR-0006](../../issues/351-ASR-0006-update-threat-model.md)'s, whose document is on `claude/351-ASR-0006-update-threats`. This one adds only what the remote path changes.

## What the path is

1. **The owner turns `remote-update` on,** a word of `data/mode.conf`. It counts only in the development or maintenance mode.
2. **The Effector server sends `update_agent`** with a bundle's size and SHA-256.
3. **The agent downloads the bundle,** and the gateway streams it to `updater` through its badge.
4. **`updater` installs it.**
   - It asks `init` whether the word is on.
   - It checks the bundle as any release: the manifest's signature with a boot key, the channel's with a release key, and the version floor.
   - It writes the other slot and restarts into it on trial.

## The keys decide everything

**While `remote-update` is on, whoever can make the server send a command can install any release the machine's keys accept.**
- **The development disks** (the DEXP and the MacBook Pro on 2026-10-29) trust the **test** boot and release keys.
- **The test keys' seeds are public text** ([publishing.md](../update/publishing.md), "Keys").
- **So on those disks the path installs anyone's code.** That includes a person who learns the agent's server account, the server's operator, or whoever controls the server.

Hence:
- **The test keys are for the maintainer's development machines only,** and only while 751's phase of active development lasts.
- **Before `remote-update` is turned on anywhere else,** the disk must trust only the maintainer's own release key and boot key, held outside the repository. That disk is written with `$MIND_RELEASE_KEY`, `$MIND_BOOT_SIGNING_KEY` and their public halves (publishing.md).
- **Nothing in 751 enforces this.** `init` does not refuse the word on a disk that trusts the test keys. `docs/profile` must not describe the path as protected.
- **The maintainer's decision (2026-10-30):** the word is not refused on such a disk, because the work goes through this path now. `init`'s warning stays (751-KRN-0185).

## Attacks, what stops them and what shows it

| Attack | Stopped by | Test | Not covered |
|---|---|---|---|
| **The server turns the permission on** | `init` takes `set-mode` from the shell's client (`BADGE_MODE`) alone. The gateway's client (`BADGE_NAMED`) and the agent's (`BADGE_NOTICE`) are denied every mode and permission, on and off, and each refusal is logged. No Effector action and no policy line names a mode, and no file the server delivers can be `data/mode.conf`: a delivery root is a directory below `data/`, never `data/` itself | `install`: stand-ins in the gateway's and the agent's places ask for all four words, on and off, and get `denied`. `tests/effector_policy_host.rs`: `deliver data/` is refused | — |
| **The Mind turns it on** | `init` lets `BADGE_MIND` turn `remote-update` off only | None: on 2026-12-31 `init` gives this client to no service, so nothing can ask with it. The task that gives the Mind its client brings the test | — |
| **The cable turns it on without the owner's leave** | The link's console takes `mode remote-update` only while the owner's `link-remote-update` counts. It never takes that word itself, nor the modes | `modes`: with the word, on and off taken and logged as the link's; without it, refused; `mode link-remote-update off` and `mode development off` refused in both. `tests/shell_host.rs` | Whoever holds the cable while the owner's word is on can switch it: that is the owner's choice |
| **An install with the permission off** | The gateway asks `init` before it asks `updater`. `updater` asks `init` itself at `install-begin` and `install-commit`, and at `fetch`, `apply` and `rollback` from the gateway's client | `effector-update`: the command answered `denied`, no byte downloaded, `updater` not asked, no boot record written. `install`: with the real gateway replaced by one that asks anyway, all five calls denied | — |
| **An install that began before the owner took the permission back** | `updater` asks again at `install-commit` | `install`: `remote-update` turned off while a bundle comes; its commit is denied | The bytes already written stay in the other slot's directory until the next `install-begin`. Nothing boots them |
| **The gateway's client of `updater` outlives the mode** | `init` runs `effector_gw` and `effector` only in the development or maintenance mode, and stops both with the last one. The last mode turned off takes `remote-update` with it | `modes`: the last mode turned off stops both and takes the word out of `data/mode.conf`; without a mode neither starts, and no process holds their clients | — |
| **The gateway installs on its own** | `updater` decides by the badge and `init`'s word, not by what the gateway says | `install`, as above | **With the permission on, a gateway that is itself taken over** can hand over any release the keys accept, and ask for `rollback` to the other slot's release above the floor. Its code is trusted to pass on only what the server's command names |
| **A release signed with an unknown key** | `updater` checks the channel with a release key and the manifest with a boot key, both of the key file the machine trusts | `install`: a bundle whose manifest another key signed, and one whose channel's signature was changed under a true timestamp, both `signature` | **The test keys** (above): with them trusted, every release is "known" |
| **A return to an older, vulnerable release** | `updater` stages only a version above the running one. The bootloader boots no slot below the floor in the boot records (351-UPD-0024, MC-9.4) | `install`: release 4, whole and signed by the machine's own keys, refused `older` by a machine that runs release 5 with a floor of 5. `updater`: a slot below the floor not booted | The floor is on the disk, not in hardware: someone with the disk can lower it ([351-ASR-0006](../../issues/351-ASR-0006-update-threat-model.md), "boot-record tampering") |
| **A release that breaks the machine** | The other slot, the trial boot, `init`'s confirmation and the fall-back (351-UPD-0006, 351-KRN-0014, MC-9.3). With a server configured, `init` confirms only once the agent has reached it (801-KRN-0242) | `updater`: a trial not confirmed falls back. `rollback`: a release that loses the server falls back | A release that boots and confirms but misbehaves later stays until the next update |
| **A command replayed, or run long after it was sent** (MC-7.5) | The agent keeps each answer in its journal and gives a repeated command the saved one. A command past its term is answered `expired`. A release already installed is refused under a new command too: it is not above the running one | `effector-update`: the command of a finished update sent again gets its saved answer and downloads nothing; the same bundle under a new command is `older`. `tests/effector_session_host.rs`: a command past its term | A bundle above the running version, withdrawn since, installs until its timestamp expires, or its channel if that comes first |
| **A huge or endless bundle** | `updater` takes at most 256 MiB, and no byte past the size begun | `install`: a bundle of 1 TiB and one that goes on past its size, both refused | How long a download lasts is bounded only by the command's term |
| **A bundle changed or cut on its way** | TLS to the pinned server (750-NET-0020), then the SHA-256 of the command, then the manifest's own list of SHA-256 | `tls`: a server with another certificate refused. `install`: a bundle of another SHA-256, one cut short and one with a byte of a boot file changed, all `digest`. `effector-update`: a download cut half way goes on and installs | — |
| **No trace of who installed what** (MC-10.3) | The gateway's audit line (command, initiator, reason, outcome) and `updater`'s log of the command, the size, the SHA-256 and the version | `tests/effector_gateway_host.rs` reads the audit of each step, `effector-update` the audit of a refused command, `install` the log of `updater` | The audit is on the machine: a release that wipes `data/` takes it along |

## Open

1. **The word on a disk that trusts the test keys.**
   - **Decided (the maintainer, 2026-10-30): not refused,** because the work goes through this path now. A refusal later would be a new decision.
   - **The warning stays,** as planned in 751-KRN-0185: with the word on and a slot that trusts the public test release key, `init` logs and the shell shows `REMOTE UPDATE ON WITH THE TEST KEYS: ANY RELEASE FROM THE SERVER IS ACCEPTED`.
   - **So the risk above holds** on every disk written with the test keys and the word: whoever reaches the server installs any code.
2. **What the owner sees while the word is on:**
   - the shell's notice (APP);
   - the agent's mark, red (751-EFF-0023);
   - nothing outside the console and the screen.
3. **The server's own security** (accounts, keys, its operators) is outside MIND Core. The table assumes only that the server can be wrong or hostile.
