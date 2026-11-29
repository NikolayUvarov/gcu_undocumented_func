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

- [ ] Host cases: NOT_FOUND for a missing name and a missing directory; the read-only refusal for `PUT`, `MKDIR` and `DELETE`. *NOT_FOUND shown; the refusal is DENIED, with the reason in `link`'s log: the line's own text needs the protocol (below).*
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

**What needs the protocol** (AGENTS.md, section 1): the line's own text `read-only volume`. An ERROR frame carries one byte, the code (protocol, sections 3 and 6), and no code means a read-only volume. Either a new code or a text after the code changes the protocol: a new edition in both languages, `linkproto`, `link` and both masters, and an explicit transition. Not done; for the owner to decide. Until then a master sees DENIED, and the machine's log has the reason.

**Tested** (LEG9's WSL2, 2026-11-29):
- **`tests/link_refusal_host.rs`**, against a stand-in volume with or without `data/link/`, writable or not, failing or not:
  - NOT_FOUND for GET_OPEN, STAT and DELETE of a missing name, and for GET_OPEN, STAT, LIST and LIST_DIR without `data/link/`;
  - DENIED with `THE VOLUME IS READ-ONLY` for PUT_OPEN, MKDIR, DELETE, MOVE and RMDIR on a read-only volume, and DENIED with the reason for every change without `data/link/`;
  - IO for a failing disk, EXISTS and NOT_EMPTY as before.
- **Not host-tested:** that `Store` applies these rules, which runs on MIND Core's `fs` alone, as 800-LNK-0027 notes for the firmware scope.
- **`link` builds** for x86_64 and aarch64 with no warnings.
- **`scripts/host_tests.sh`** in full, after `./02_build.sh`, with `MIND_SSHD`: passed.
- **The x86 QEMU suite `link`**, on LEG9: passed. Its disk is writable, so it checks that a writable `data/link/` answers as before: `put`, `get`, `ls`, the log, and its refusals (`no such file or directory`, `not allowed`, `not empty`).

**Not done** (MC-12.3):
- the board criterion: the boards' cards hold the `link` of `fast-test` 79e8ff7ac, and writing a card is the maintainer's. It waits for a card with this `link`;
- the line's text for a read-only volume, above.

## Related

[100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md), [100004-MOB-0005](100004-MOB-0005-the-allwinner-mmc-controller.md) (the card's writes), [100004-LNK-0052](100004-LNK-0052-effector485-notices-a-boards-reboot-and-keeps-out-of-its-firmware.md).
