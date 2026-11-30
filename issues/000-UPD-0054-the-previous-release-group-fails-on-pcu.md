# 000-UPD-0054 — "aarch64: an update from the previous release" fails on pcu: the updater stops after its metadata line

**Type:** the `previous` suite, `updater` · **Owner:** `UPD` · **Priority:** P2 · **Status:** in progress (2026-11-30: cause named, fix made, three pcu runs passed; closed once it lands) · **Blocked by:** — · **Roadmap:** track A · **Constitution:** MC-12.2

## Problem

The group failed on pcu in two gates running, and passed when run again alone on x32 both times:

| Gate | pcu | The rerun on x32 |
|---|---|---|
| r194 (2026-11-30) | FAIL, 2353 s | PASS, 213 s |
| r196 (2026-11-30) | FAIL, 2359 s | PASS, 247 s |

The group passed in every gate before that, on x32 and acc1 (rounds 190 to 193 and 195), but never ran on pcu there.

**What the r196 log shows** (`logs/r196/pcu-05` on pcu):
- the old release updated itself through the link, and slot B booted on trial;
- the kernel confirmed the trial boot, and the shell prompted;
- `previous_suite` then waited for `[UPDATER] SLOT B CONFIRMED ON THE DISK` and failed without it.

**The updater's lines stop early.** Its log ends at `[UPDATER] METADATA: CHANNEL stable VERSION 6, … KEPT IN SLOT B`, and every read of it after that was empty. Neither of the lines that should come next was printed:
- `[UPDATER] STORE: …`, which comes once `Store::open` answers;
- `[UPDATER] TRIAL BOOT: CONFIRMED ON THE DISK ONLY ONCE INIT CONFIRMS IT`.

So the updater was still inside `raise_floor`, `drop_bundle` or `Store::open` (the block store) when the check stopped reading.

**Not known yet:**
- whether it was waiting on the block store, which mounts after `keystore` gives it a device key;
- or whether it was blocked for good;
- why only pcu shows it: it has 4 cores, the fewest of the lanes, and the group ran nearly 40 minutes there, most of it before the trial boot.

## The cause (2026-11-30, from r196's pcu log and r196's x32 runs)

**The updater waits on the block store's mount before it confirms a trial on the disk.**
- **Where it waits:** at its start the updater opened the block store (`Store::open`, `blockstore::stat`) before its loop. The block store answers only once its mount is done.
- **How long the mount takes:** after a release was kept, the mount on a trial boot takes about 3300 block requests of its own.
  - On x32 (r196's two runs), the updater's `STORE: RELEASES ARE KEPT` line came once the block store's system calls had reached 3391 and 3387.
  - On pcu, the block store had reached 2851 when the check gave up.
  - Through all of pcu's run, the updater stayed in `IPC_WAIT` with 593 system calls, while the block store's CPU ticks rose from 106 to 1262.
- **So:** the confirmation on the disk, which comes in the loop after init answers, came only after the mount. On pcu that is later than the check's count of reads.
- **Not blocked for good:** the block store was working the whole time. Why its mount after a kept release takes that many requests is the block store's (STO), and is not this task.

## Plan

1. Run the group alone on pcu, and keep the whole QEMU log with every service's lines (`dmesg`, `logs` of `updater` and `blockstore`) at the point where the check gives up.
2. Name what the updater waits for. If it is waiting, make the check wait on that event with a deadline instead of a count of reads. If it is blocked, fix the updater.
3. Run the group three times on pcu.

## Progress

- **2026-11-30, the fix in the updater** (branch `claude/000-UPD-0054-trial-confirmed-before-the-store`):
  - a boot not on trial opens the store at its start, as before;
  - a trial boot opens it once its trial is answered: after the confirmation is written on the disk, or when the record needs none;
  - one method, `keep_store`, opens the store once and keeps the running release, and every path calls it;
  - while a trial waits, nothing used the store anyway, as staging and rollback wait for the confirmation;
  - the check's wait is not changed.
- **2026-11-30, the runs of b1d3857ed7:**
  - **On pcu, three runs of "aarch64: an update from the previous release" passed.** They took 2338 s with the previous release's build, then 164 s and 164 s.
  - **In each log, the confirmation came at line 415:** `SLOT B CONFIRMED ON THE DISK` while the block store was still mounting. Before, it came only after the mount.
  - **In this session's container (QEMU under TCG):** the same group passed, its confirmation on the second `ps`, at the block store's 294th system call.
  - **The groups the change touches passed:**
    - "x86: an update from the previous release" on x32 (179 s);
    - "x86: the updater and an update through the link" on acc2 (1516 s);
    - "aarch64: the updater and the modes" on acc1 (1229 s).
  - **Not a proof:** these are runs on those machines, through Effector (MC-12.2).

## Acceptance criteria

- [x] The cause is named from a pcu run (r196's log; see The cause).
- [x] The fix is made in the updater: a trial boot opens the store after its confirmation.
- [x] The group passes three times running on pcu (b1d3857ed7: 2338 s, 164 s, 164 s).

## Related

- 351-UPD-0033: the updater keeps its releases in the block store (`Store::open`).
- 801-UPD-0045 and 0046: a trial and what ends it.
