# 750-EFF-0051 — The MIND agent's functions beside the Effector's other agents

**Type:** comparison, plan · **Owner:** `EFF` · **Priority:** P1 · **Status:** in progress (2026-12-20) · **Blocked by:** — · **Main task:** [750](750-effector-agent.md) · **Constitution:** MC-6.7, MC-7.1, MC-12.1, MC-12.3

**Asked by:** the maintainer, 2026-12-20: «ни один effector не может выполнять команду скриншота … почему есть различия в функционале mindcore-os и effector-server для остальных платформ? Посмотри, что сделано в эффекторе на данный момент и подтяни функционал до него».

## Problem

The Effector server's Linux and Windows agents do things MIND's agent does not. Every gap should be either closed or recorded with the reason it stays open. A screenshot looked like one of these gaps, but it is not.

## The screenshots asked for, 2026-12-10 to 2026-12-20

Read from the server's operation history (`GET /api/v1/operations?week=…`) on 2026-12-20, and asked again that day at 17:08 UTC.

| Agent | Result | Why |
| --- | --- | --- |
| `mind-core-i7-3615qm` (MacBook, MIND) | completed 2026-12-12 and 2026-12-20, 1280x800 PNG, the desk as it was | the agent's capture works |
| `mind-orangepi-zero3`, `mind-a733-live`, `mind_bc5d2f3b851df7a6` (MIND) | completed 2026-12-10 to 12-13 | the same |
| `mind-core-i7-3615qm` | `timeout` 2026-12-18 11:11 | the agent did not take the command in its 30 s; it was not answering then |
| `mind-poco-c40-sd` (MIND) | `failed: denied` 2026-12-16, 2026-12-20 (twice) | the owner's policy on the card has no `screen on`; the gateway refuses `open-screen` (`Ask::Screen`, libmind/src/effector/policy.rs) |
| `mind-n95` (MIND) | `failed: audit`, then `failed: journal` 2026-12-16 | its gateway could not write its audit, then the agent its journal; offline since |
| `I9` (Windows) | completed 2026-12-20, 800x225 of 5120x1440 | — |
| `kylinos` (Linux, X11) | completed 2026-12-20, 800x600 | — |
| `orangepi4pro`, `acc-2` (Linux) | `interactive_session_unavailable` | no X11 session and no readable framebuffer: no one is logged in at a display |
| `PCU` (Linux, Wayland) | `interactive_session_unavailable` | the desktop's portal permission was never given (`scripts/configure-wayland-screenshots.sh --user NAME allow` in sst-test-deploy) |

So the MIND agent captures the screen, with one known gap: on a machine with two screens or more, `wm` lends a desk, and the capture then shows `wm`'s old screen. On the Ryzen it was black in every pixel. [177-KRN-0424](177-KRN-0424-the-screenshot-while-a-desk-is-lent.md) (KRN) makes it the first screen's part of the desk. The POCO needs the owner's `screen on`: `effector policy allow "screen on"` at its shell, or `--effector-allow "screen on"` when its card is written. The agent cannot grant itself that word, by design.

## What the other agents do, and MIND

Sources: sst-test-deploy e61d6c7 (hesere 1.2.0.283): `server/agent_protocol.md`, `docs/agent-handles.md`, `agent/linux/worker.go`, `agent/agent-modern/`. MIND: `main` 519cd5bc5.

| Function | Linux / Windows | MIND | Here |
| --- | --- | --- | --- |
| `screenshot` | X11, Wayland portal, framebuffer / the console desktop | the compositor's capture under `screen on` | done (750-EFF-0007); two screens wait for 177-KRN-0424 |
| `collect_logs`, `collect_file`, `deliver_file` | yes | through the gateway, policy roots | done |
| `start_service`, `stop_service`, `restart_service` | yes | policy-named services through `init` | done |
| `performance_measure` | yes | yes | done (750-EFF-0016) |
| `reboot` (contract 1.6) | yes | yes | done (750-EFF-0044) |
| `update_agent` | the agent's binary | a developer's release to the signed updater | done (751-EFF-0023) |
| `install`, `uninstall`, `reinstall` | scripts and packages | signed MIND packages (`deploy`) | done (750-EFF-0008) |
| `direct_v1`, `direct_session_v1` | Linux | yes | 750-EFF-0046; 750-EFF-0050 in the landing queue |
| telemetry | yes | yes | done (750-EFF-0014); temperatures wait (750-EFF-0047) |
| `exec_v1` | any shell command | `health`, `reboot`; `panelgrid <line>` with 100005-EFF-0049 | stays narrow: MIND gives the server no shell (501, MC-7.1) |
| `cancel_command` | yes | answered `denied`: a cancelled command stayed `sent` until the server's timeout | **[750-EFF-0052](750-EFF-0052-cancel-command.md)** |
| `process_stop_v1` | SIGTERM/SIGKILL, TerminateProcess | no | **0053, open**: stopping another program needs `init`'s stop by PID and an owner's word; KRN's part asked for when it starts |
| `console_v1`, `console_users_v1` | the interactive console | no | **0054, open**: the shell over the server's console frames (`POST /api/commands/console`, 32 KiB frames); needs a shell session lent to `effector` (APP, KRN) |
| `hardware_collect` | the server's shell probe through `exec_v1` | refused: no shell | **0055, open**: a native `effector_hardware_v1` answer; the server's part (sending MIND a `hardware` command instead of the probe) filed with it |
| `refresh_config`, `update_agent_config`, `set_hostport`, `uninstall_agent` | the ConfigAgent's own configuration | no | stays: the owner changes the agent's configuration and policy on the machine only (MC-6.7) |
| `powershell_v1`, `collect_registration` | Windows | — | not MIND's |
| `link_v1` | the cable's Linux host | — | not MIND's |

## Plan

1. [x] The screenshots explained (above), with a capture from a MIND machine on 2026-12-20.
2. [ ] `cancel_command`: [750-EFF-0052](750-EFF-0052-cancel-command.md).
3. [ ] `process_stop_v1`, the console and `hardware_collect`: each its task when started, with its requests to KRN, APP and the server.

## Related

[750-EFF-0007](750-EFF-0007-gateway-service.md), [docs/effector/protocol.md](../docs/effector/protocol.md), [knowledge/16](../knowledge/16-effector-direct-lan.md).
