# 100004-LNK-0053 — `link`: a missing name answers NOT_FOUND, and a volume it cannot write says so

**Type:** service (`link`) · **Owner:** `LNK` · **Priority:** P3 · **Status:** in progress (2026-11-29) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-12.1

## Problem

On 2026-11-29, on both Orange Pi boards, the cards were read-only and had no `data/link/` (`[INIT] link: NO FILES IN data/link (NotFound)`). This is 100004-MOB-0004's progress.
- `GET_OPEN` and `STAT` of a missing name answered IO (3); the protocol names NOT_FOUND (1) for that.
- `LIST` and `PUT` answered IO (3) as well. So an operator cannot tell a missing name from a failing disk, or from a volume that cannot be written.

## Plan

1. A missing name, and a missing `data/link/`, answer NOT_FOUND.
2. A write to a read-only volume answers a refusal that says so, in the line's error text: `read-only volume`.
3. Host tests in `link`'s own tests, against a read-only stand-in volume.

## Acceptance criteria

- [x] Host cases: NOT_FOUND for a missing name and a missing directory; the read-only refusal for `PUT`, `MKDIR` and `DELETE`.
- [ ] On a board with a read-only card (MC-12.1): `get` and `stat` of a missing name say NOT_FOUND, and `put` says the volume is read-only.

## Progress (2026-11-29)

**Plan steps 1 and 3 made** on `claude/100004-LNK-0052-effector485-through-firmware`, and step 2 as far as the protocol allows.

**Why the boards answered IO.** On their read-only cards `init` could not make `data/link/`, so it granted `link` no client for it (`[INIT] link: NO FILES IN data/link (NotFound)`). Every request on an empty slot failed `NoService`, which `link` answered IO. A missing name with a client was NOT_FOUND already.

**What changed in `link`:**
- **The rules** are in `link/src/refusal.rs`, with the protocol's codes checked against `linkproto`'s at compile time:
  - a missing name is NOT_FOUND;
  - without `data/link/`'s client, a request that reads (GET_OPEN, STAT, LIST, LIST_DIR) is NOT_FOUND, since nothing is there;
  - a request that changes it (PUT_OPEN, PUT_DATA, PUT_CLOSE, DELETE, MKDIR, MOVE, RMDIR) is DENIED, as on a volume that answers `ReadOnly`. DENIED is the protocol's code for a request the slave does not allow;
  - a disk that fails stays IO.
- **The log says why** a change is refused: `[LINK] A CHANGE TO data/link/ REFUSED: THE VOLUME IS READ-ONLY`, or `… NO data/link/ FROM INIT, WHICH THE VOLUME COULD NOT MAKE: A READ-ONLY VOLUME, OR NO DISK`. `link` cannot tell those two apart without the client; `init`'s and `vfs_server`'s lines say which.
- **`Store`** checks the client in `scope`, and names each request's kind where a volume's error is mapped.
- **effector485 and mindlink** say for DENIED `… a volume the other end cannot write …`.
- [mindlink.md](../docs/link/mindlink.md), "What the cable may do on MIND Core", and its Russian version say so.

**What needed the protocol** (AGENTS.md, section 1): the line's own text `read-only volume`. An ERROR frame carries one byte, the code (protocol, sections 3 and 6), and no code meant a read-only volume. Left for the owner here, and made later the same day, below.

**Tested** (LEG9's WSL2, 2026-11-29):
- **`tests/link_refusal_host.rs`**, against a stand-in volume with or without `data/link/`, writable or not, failing or not:
  - NOT_FOUND for GET_OPEN, STAT and DELETE of a missing name, and for GET_OPEN, STAT, LIST and LIST_DIR without `data/link/`;
  - DENIED with `THE VOLUME IS READ-ONLY` for PUT_OPEN, MKDIR, DELETE, MOVE and RMDIR on a read-only volume, and DENIED with the reason for every change without `data/link/`;
  - IO for a failing disk, EXISTS and NOT_EMPTY as before.
- **Not host-tested:** that `Store` applies these rules, which runs on MIND Core's `fs` alone, as 800-LNK-0027 notes for the firmware scope.
- **`link` builds** for x86_64 and aarch64 with no warnings.
- **`scripts/host_tests.sh`** in full, after `./02_build.sh`, with `MIND_SSHD`: passed.
- **The x86 QEMU suite `link`**, on LEG9: passed. Its disk is writable, so it checks that a writable `data/link/` answers as before: `put`, `get`, `ls`, the log, and its refusals (`no such file or directory`, `not allowed`, `not empty`).

**Not done** (MC-12.3): the board criterion. The boards' cards hold the `link` of `fast-test` 79e8ff7ac, and writing a card is the maintainer's. It waits for a card with this `link`.

## Progress (2026-11-29, later): READ_ONLY

**The maintainer's decision** (2026-11-29, «это пока сделай», through the owner's session): a refusal code of its own, as one of the protocol's additions of 2026-11-29 within versions 1 and 2 (with 100004-LNK-0052's uptime), so that old masters and old slaves keep working.

**First, what an old master does with a code it does not know.** A stand-in slave in Python (this session's `bench/newslave.py`) refuses each change with code 10. Against it, on LEG9:
- **mindlink:** the bench's `mindlink.exe` of 2026-10-31 and `main` 358aa4ee7's mindlink said `mindlink: refused (code 10)` for `mkdir` and `rm` and exited 1. The next `hello` and `ls` were answered: nothing crashed or lost its frames;
- **effector485:** the bench's `effector485.exe` of 2026-10-31 (API 1.0) and `main`'s, as daemons, failed the `mkdir` with `refused: refused (code 10)` and stayed online.

**What changed:**
- **The protocol** ([protocol.md](../docs/link/protocol.md) and its Russian version):
  - READ_ONLY (10), the next free code in section 6, for a change where the slave's storage cannot be written: its volume is read-only, or holds no directory for it that could be made;
  - a name or a grant that does not allow a change is still DENIED;
  - a slave from before says DENIED or IO there.
- **`linkproto`:** `code::READ_ONLY`.
- **`link`** (`refusal.rs`): a change on a volume that answers `ReadOnly` is READ_ONLY, and so is one without `data/link/`'s client. Without the client `link` cannot tell a read-only volume from no disk, and READ_ONLY's definition covers both; the log says which may be the cause. This replaces the DENIED of the first commit. A name the volume does not allow stays DENIED.
- **`mindlink serve`** answers READ_ONLY where its host's file system is read-only (`ErrorKind::ReadOnlyFilesystem`).
- **mindlink and effector485** say `the other end's volume is read-only`.
- [mindlink.md](../docs/link/mindlink.md) and [effector485.md](../docs/link/effector485.md), with their Russian versions, say so.

**Tested** (LEG9's WSL2):
- **`tests/link_refusal_host.rs`:**
  - READ_ONLY for PUT_OPEN, MKDIR, DELETE, MOVE and RMDIR on a read-only volume, and for every change without `data/link/`, each with its reason;
  - DENIED for a name the volume does not allow;
  - NOT_FOUND, IO and EXISTS as before.
- **effector485's `a_read_only_volume_in_words`:** the stand-in board refuses MKDIR with READ_ONLY. `mindlink mkdir` says `the other end's volume is read-only (code 10)`, and so does a `mkdir` operation, the daemon still online.
- **`link` builds** for x86_64 and aarch64 with no warnings.
- **With both additions:** `./02_build.sh`, then all of `scripts/host_tests.sh` with `MIND_SSHD`, passed; so did the x86 QEMU suite `link`, on a writable disk, so its changes answered as before.
- **Not host-tested:**
  - that `Store` applies the rules: it runs on MIND Core's `fs` alone;
  - `mindlink serve`'s read-only file system: making one needs a mount.

**Not done** (MC-12.3): the board criterion still waits for a card with this `link`. The new master with the boards' `link` from before is in 100004-LNK-0052's progress: that `link` answers a `put` IO, not READ_ONLY.

## Related

[100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md), [100004-MOB-0005](100004-MOB-0005-the-allwinner-mmc-controller.md) (the card's writes), [100004-LNK-0052](../issues-done/100004-LNK-0052-effector485-notices-a-boards-reboot-and-keeps-out-of-its-firmware.done).
