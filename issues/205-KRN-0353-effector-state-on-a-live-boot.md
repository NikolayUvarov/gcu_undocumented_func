# 205-KRN-0353 — The Effector services' private state on a live boot

**Type:** `vfs_server`, `init` · **Owner:** `KRN`; MOB / Codex may make it on its own branch under this number; the services' side is EFF's ([requests-EFF.md](requests-EFF.md)) · **Priority:** P1 · **Status:** in progress (2026-12-12, joint ISO checks passed on both architectures, A733 agent and audit observed) · **Blocked by:** the gate and landing with 205-EFF-0042 · **Roadmap:** H / [205](205-aarch64-boards.md), [750](750-effector-agent.md) · **Constitution:** MC-3.1, MC-6.6, MC-12.1, MC-12.3

## Problem

MOB's request of 2026-12-12 ("Writable private Effector state on an A733 Live boot"), for 205-MOB-0023 and 205-DRV-0140.

- **What fails.** On a live boot the boot volume is read-only in memory (352-KRN-0268).
  - init makes `effector`'s and `effector_gw`'s private directories in the boot volume's `system/` (`private_dir_of`, 351-NET-0005), and that fails there.
  - On MOB's installed image 8bfd4fefe, with a pinned token-none configuration and the network grant, `effector` said `CANNOT WRITE system/effector/machine`.
  - The gateway could not write its audit, and the agent retried about every 31 s.
- **Why a plain `ram:` directory is not the answer.** `vfs_server`'s private directories exist only below the boot root's `system/` (`vfs_server/src/zone.rs`, `PRIVATE`).
  - A badged service gets `ram:`'s root read-only.
  - The user's client gets `ram:`'s root writable. The agent's token in a plain `ram:` directory would therefore be open to the shell, which a boot from the disk does not allow. This task must not make that weakening.
- **The model:** link's files on a live boot, `ram:link/` (205-KRN-0346).
  - link's files are its own work, so a scope suits them.
  - The Effector services' directories are private by badge, so they need the zone rule on `ram:` as well.

## Plan

1. **`vfs_server`: `ram:system/` keeps the boot root's rule.**
   - On the `ram` volume, `system` below the root becomes the `System` zone, as on the boot root.
   - Each of `PRIVATE`'s directories there opens to its badge alone, and everything else in `ram:system/` is hidden.
   - The rest of `ram:` is unchanged. `ram:system/` becomes reserved on every boot, which no boot uses today.
2. **`init`, on a live boot alone (`self.live()`).**
   - It makes `ram:system/` and then each service's private directory there, in place of the boot volume's. It does this before each start, as now.
   - It gives `effector` and `effector_gw` the word `state=ram:system/<their directory>` after their own words, as link gets `files=`.
   - On a boot from a disk nothing changes, and no `state=` word is given.
3. **What stays read-only:** the owner's directory `data/effector/` (configuration and policy) stays on the boot volume. No service gets the RAM disk whole, only its own private directory.
4. **The services (EFF's part).**
   - They take `state=` and keep their files there.
   - They say that the state is volatile, gone at the next boot: in the log, in the hello to the server, and in `effector status`.
   - They claim no durable replay, no update kept across a boot, and no identity across boots (MC-12.3).
5. **Tests.**
   - A host test in `tests/vfs_zone_host.rs` covers three cases:
     - the user's badge neither lists nor opens `ram:system/effector`;
     - `BADGE_EFFECTOR` opens and writes it;
     - `BADGE_EFFECTOR_GW` does not open `effector`'s directory.
   - A check in the live ISO's suite (`iso_suite`, beside `live_link_check`) covers the live boot:
     - `effector`, with a pinned token-none configuration, starts and writes its state in `ram:system/effector`;
     - the gateway writes its audit;
     - the shell sees neither.

## Acceptance criteria

- [x] The host test, failing on `main` before the change.
- [ ] The live ISO check on x86 and aarch64. The other suites are unchanged (the gate).
- [x] On the A733's Live boot (MOB), recorded with the build IDs:
  - the agent starts with its network grant and writes its state;
  - it says that the state is volatile;
  - the gateway's audit is written.

  QEMU is not the board (MC-12.1).

## Progress on 2026-12-12

- The host reproduction using the RAM root decisions of main `9cdf17a0c` and its zone code returned Writable for the user at `ram:system/effector` where Hidden was required. No credentials were used.
- MOB's init and VFS change reserves the root name, filters listings before pagination, keeps the boundary in delegated scopes and denies formatting a RAM disk with private state. A separate maintenance ISO checks directory creation and shell refusals without supplying a server or token.
- The first directory-only checks preceded 205-EFF-0042. See the joint Live check below.

### Test results

The 10 zone tests passed on the host. The x86_64 and aarch64 4-CPU
QEMU iso suites passed on the MOB branch (58a400e2d binaries, 7686737c7
tests, merged to fast-test as 550d142a2). A separate maintenance ISO
observed both private directories being created, both list and read
attempts refused from the shell, no private names in the parent listing
and a refused RAM format. The first aarch64 run checked the wrong case
for the refusal. The repeat required the exact utility output
`FORMAT: Denied`. The ordinary Live image also refused shell creation
of the private path. The CD and USB boots, installation, Link transfers
and reboot passed. No server, credentials or service file writes were
used to qualify the directory boundary. The x86_64 VFS and editor suites also passed, including
ordinary RAM format and saving through a scoped client. The service
and native checks above remain open.

## KRN's review — 2026-12-12

Of 58a400e2d and 7686737c7 on `codex/205-MOB-0023-a733-qualification`: `vfs_server`'s zones, init's `make_dir`, `private_dir_of` and `state=`, and the tests.

**Accepted for landing.** It does what the plan says, and nothing wider:

- `Zone::root` gives `ram:` its own root zones: `RamRoot` for the user's client, `RamReadOnly` for every other badge. Below them `system` is `RamSystem`, which applies the boot root's `PRIVATE` rule: the owner's directory is writable, everything else is hidden.
- The user cannot make, remove or rename `ram:system`, nor rename anything into it. The walk refuses to make it for a badge that owns no private directory, and `Remove` and `Rename` require `Writable` for the name itself.
- A FAT short name of a private directory (`EFFECT~1`) is not in `PRIVATE`, so it is hidden too.
- A listing of `ram:system` is filtered before the page offset. A scope of `ram:` or of `ram:system` keeps the same rules (`Zone::scope`), and a read-only scope stays read-only.
- `format ram:` is refused while `ram:system` exists. On a live boot init makes it at boot, so the RAM disk cannot be formatted there. Ordinary boots are unchanged.
- init passes `state=ram:system/<dir>` only on a live boot, and says `PRIVATE VOLATILE STATE` once the directory is made. On other boots the directories stay in the boot root's `system/`.

Notes:

- The ISO suite boots a second, maintenance image. The gate's ISO groups take one boot longer.
- The services do not read `state=` yet. Until EFF's part lands, the agent on a live boot still finds no writable state, as before. This change alone qualifies no service (MC-12.3).

It may land with 205-KRN-0352 from the same branch. It changes no system-call ABI and no IDL.

## Related

- [205-KRN-0346](205-KRN-0346-links-files-in-ram-on-a-live-boot.md): link's files in `ram:link/` on a live boot.
- 351-NET-0005: the private directories of `system/`. [750-KRN-0120](../issues-done/750-KRN-0120-writable-scopes-for-a-service.done): a service's writable scopes.
- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md): MOB's reproduction and the A733's Live image.

## Joint Live check

2026-12-12. The four-vCPU QEMU ISO suites passed on x86_64 and aarch64
at efc9e9103 with 205-EFF-0042, including the volatile marker, the
refused update and shell refusals on both directories. Full gate pending.

On [trial 8](205-MOB-0023-a733-boot-and-device-baseline.md#native-live-agent-on-the-a733), operation 12731 recorded the volatile audit directory
at 6.398 s, the network grant at 6.402 s and the volatile agent directory
at 6.431 s. The gateway logged its policy reload audit at 6.446 s with no
write error. The agent recorded its machine at 6.529 s and made a fresh
identity. Early NoNetwork retries ended after DHCP. Pinned TLS completed
at 22.527 s, the agent was accepted at 22.706 s, awaited activation at
22.804 s and sent telemetry at 27.957 s. The server reported it online
and last_seen advanced through the loaded test. The owner policy was
off. No remote job ran. The identity and audit are lost on reboot.
