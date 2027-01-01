# 800-LNK-0023 — `build_and_write.sh --keep-effector`: the Effector agent's files kept across a write

**Type:** tool · **Owner:** `LNK` · **Priority:** P1 · **Status:** in progress (2027-01-01) · **Blocked by:** [EFF](requests-EFF.md#boot-medium-and-machine-identity) and effector-server 126 for the portable identity checks only · **Main task:** [800](800-mind-link.md) · **Constitution:** MC-12.6

## Problem

EFF's request (`LNK/2026-10-24T0811Z-EFF-…build-and-write-keeps-the-effector-agents-files.md`, 5bb717b0):
- **The agent stays down after each new stick.** The MacBook's sticks of 2026-10-23 and 2026-10-24 came up in the maintenance mode, but the Effector agent did not start.
- **The cause.** The write wipes `data/effector/` (`effector.conf`, the owner's `policy`, `agent_id`) and `system/effector/` (the agent's ID, journal and token). `effector` exits for want of its configuration, and `init` quarantines it.
- **The owner's step.** Only the owner's shell writes those trees on the machine, and the link writes only `data/link/`. So after each write the owner ran `start.msh` at the keyboard, and the server saw a new agent that needed activation.

## Plan and what was done

- **`--keep-effector`** (`scripts/build_and_write.sh`), as `--keep-wifi` keeps keystore's files:
  1. **Before the write,** it saves `data/effector/` and `system/effector/` from the old disk's volume `MIND CORE` into `~/.config/mind/effector/{data,system}`, the directories 700 and the files 600.
     - The copy is made whole into `….next` and only then takes the place of the old save.
     - A disk with no agent leaves the last save as it is, and a fresh disk uses it.
  2. **After the write,** it puts them back on the new volume, and checks each saved file against the disk by `cmp`.
  3. **The answers waiting for their ACK** (`artifact`, `result`, `bench`) are kept. EFF says that is safe: the journal names their command.
- **The owner decides once:** the saved files come from the owner's own disk, and only the owner's write puts them on the next one (MC-12.6).
- **Docs:** the script's header, and `docs/write-disk.md` with its Russian version.
- **Checked on the host:** the copy and the read-back helpers, on directories:
  - 6 files saved with 700/600;
  - put back and compared, beside a file the image ships;
  - a volume with no agent left the save as it was.

## Boot medium and machine identity

**Open follow-up from the maintainer, 2027-01-01.** The same endpoint
after a rewrite presumes the same computer and the same boot medium.
For [352](352-installable-media-for-pcs-and-arm-devices.md) and
[801](801-the-bench-stays-manageable.md), preserve a distinct pair
`(boot_media_id, machine_id)` across the writer, the native agent and
the server. The operator should see both the label of the medium
(e.g. `Transcend`) and the hostname selected by Effector.

- LNK owns provisioning and the writer checks. Put a non-secret unique
  marker on the boot disk outside the replaceable slots. Preserve it and
  its label on that disk with `--keep-effector` and
  [`--keep-settings`](800-LNK-0024-keep-the-owners-settings-across-a-write.md).
  A new disk needs a new marker even if it uses the same image, volume
  name or saved preferences. Keep per-disk state out of distributable images.
- [EFF](requests-EFF.md#boot-medium-and-machine-identity) owns detecting
  the host and reporting both parts. A portable profile must allow
  Effector to choose the new computer's ID and name. A saved identity
  from another computer must never override that choice.
- Coordinate the format and tests through Effector inbox
  `20270101T110804.643069798Z-01050645bec82f3e`
  (submitted and read back on 2027-01-01, local task 126 in
  `sst-test-deploy`). Keep the media ID distinct from the display label.
  Report the disk and agent versions for each test (MC-12.1, MC-12.3).

## Acceptance criteria

- [x] The helpers save, put back and read back the agent's files, and keep the last save when the disk holds none (host check above).
- [ ] On the same MacBook Pro, the same stick rewritten with `--keep-effector --mode=maintenance` brings the agent up as the same `mind_…` endpoint, with no owner step and no new activation.
- [ ] Reboot, switch slots and rewrite the same stick on A. Keep both IDs.
- [ ] Move the stick A → B → A. Verify one medium and separate computers,
  including when both have the same CPU model and memory size. A queued
  update for A never reaches B. On return, only a reliably recognized A
  can resume A's work. Keep an uncertain registration isolated.
- [ ] Two sticks with the same label get distinct medium IDs. An installed
  target inherits no marker, credentials, pending commands or journal
  from the installer. Check a copied marker and a missing marker too.

The saved files may hold the agent's token: never printed, logged or committed.

## Progress

- **2026-10-24, the first write with `--keep-effector` kept nothing.** The maintainer inserts the disk only when the writer's window asks for it, and both saves ran before that. They found no volume `MIND CORE` on disk 4 and went on quietly.
  - `--keep-wifi` has the same flaw, but its earlier save was still good, so the Wi-Fi keys came back.
  - The agent's three files were put on the new volume by hand, from EFF's kit (`data/effector/{effector.conf, policy, agent_id}`, as `start.msh` puts them), and read back.
- **The fix.** Before the saves, the script looks for the old disk's `MIND CORE` once. If it is not there, it asks for the disk and waits up to `OLD_DISK_WAIT` (600 s); Enter goes on without it.
  - When nothing was saved before either, `--keep-effector` now says loudly that the agent is not kept.
  - Checked on the host with a stand-in for Windows: the disk found on the third poll, and the wait ended at its time when it never came.

- **2027-01-01, the disk's own marker, the writer's half.** `scripts/build_and_write.sh` leaves `data/bootdisk/medium.conf` on every disk it writes (`scripts/boot_medium.py`; the format in [docs/write-disk.md](../docs/write-disk.md), sent to EFF on 2027-01-01, its place corrected in `EFF/2027-01-01T1215Z-LNK-the-marker-lies-in-data-bootdisk.md`).
  - **The disk written keeps its own,** read before the write and put back after it, with any options or none. One without a marker gets 16 random bytes, and the name Windows gives it as its label. `--media-label=` names it, `--new-media-id` tells two copies apart.
  - **It is not among a machine's settings:** `--keep-settings` leaves `data/bootdisk/` out, so another disk never gets it. Images hold none.
  - **Checked on the host:** the file's rules, what a write leaves on a disk with and without a marker, and the script's steps with a stand-in for Windows: a whole write of a board's card, its marker back as it was, with `--media-label=` and with `--new-media-id`. On this PC the two pieces of PowerShell ran on Windows itself: the first read two disks that hold no MIND Core, the second wrote and read back the file in a scratch folder.
  - **Not done:** no disk was written with it. Nothing on MIND Core reads the file yet: the agent's half is EFF's. A disk made by another tool (`scripts/write_usb_linux.py`, `dd`, the installer of 352-UPD-0048) has no marker.

## Related

[800-LNK-0014](../issues-done/800-LNK-0014-build-and-write-in-the-repository.done), 750-EFF-0012, 750-EFF-0013.
