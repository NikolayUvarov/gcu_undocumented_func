# 178-KRN-0337 — `init` gives `tts` workers by its line of `data/memory.conf`, as `nnd`'s

**Type:** `init` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-09: made on its branch) · **Blocked by:** — · **Main task:** [178](178-models-on-every-accelerator.md), for APP's [178-APP-0166](178-APP-0166-the-cpu-fully-neon-and-several-cores-for-mind-nn.md) · **Constitution:** MC-2.5, MC-3.11

## Problem

APP's request of 2026-12-09 (`requests-KRN.md`, "`tts`'s workers by its line of `data/memory.conf`, as `nnd`'s"):
- **`mind::nn_pool`** (APP's, in the landing queue) runs a program's large products over workers of itself (262-KRN-0163). A program the loader starts gets workers from its line of `data/memory.conf`.
- **`tts` is started by `init`,** which read its line for the memory quota alone (252-KRN-0230). So the neural voice stayed on one CPU.

## Plan

1. **With a line:** `init` starts `tts` with `SPAWN_WORKERS` and a task quota of `NND_TASKS` (32), as `nnd`.
   - The quota is a ceiling; the kernel bounds live workers by the online CPUs.
   - The log says `[INIT] tts: n MIB AND WORKERS BY data/memory.conf`.
2. **Without a line:** the default quota and no workers: `[INIT] tts: NO LINE IN data/memory.conf: THE DEFAULT QUOTA, NO WORKERS`.
3. **`tts_holdings_check`** (the `tts` suite, in "x86: services, storage, audio") checks:
   - the line;
   - the task quota (32 with a line, 0 without).
4. **APP's side** (starting the pool in `tts`) is APP's.

## Acceptance criteria

- [x] `init` builds for x86 and aarch64 with no warning.
- [x] The `tts` suite passes on x86 QEMU: the line, 48 MiB and a task quota of 32 with a line, and none without one.
- [ ] Every QEMU group on both architectures passes (the landing gate).

## Progress

2026-12-09, on `claude/178-KRN-0337-tts-workers-by-its-line`, in this session's container (QEMU 8.2.2, 4 vCPUs):
- **Built** for x86 and aarch64: `init` with no warning.
- **x86 `tts` suite:** passed, `PASS: tts's holdings (252-KRN-0230): … 48 MiB and workers (a task quota of 32, 178-KRN-0337) by its line of data/memory.conf, read at a restart, and 16 MiB without one`.
- **Not tested here:** `tts` starting a worker. APP's pool is not in `tts` yet; the right and the quota are what this task gives.

## Related

- 252-KRN-0230: `tts`'s quota by its line.
- 262-KRN-0178: `nnd`'s workers by its line.
- 801-KRN-0333: two workers on one CPU.
