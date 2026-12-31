# 205-UPD-0068 — A package built outside this repository, installed, run and rolled back on the A733

**Type:** acceptance test, documentation · **Owner:** `UPD`; the board runs MOB · **Priority:** P2 · **Status:** open (2026-12-30) · **Blocked by:** the outside team's native program for the board run; the test itself waits for nothing · **Roadmap:** H / 205 · **Constitution:** MC-3.11, MC-9.2, MC-9.8, MC-12.1, MC-12.3

## Problem

MOB's request of 2026-12-14. An outside team ships a recorder for the A733 as a signed package. Version 0.1.12 holds a GNU/Linux program with the interpreter `/lib/ld-linux-aarch64.so.1`: well signed, and unable to run as a native program. A good signature and an ABI label say nothing about that. Nobody outside can check a package before it is on the machine, and nothing here shows the whole way of one.

## Plan

1. **A test package made as an outsider makes it:** a small aarch64 `libmind` program built outside the source tree with the documented toolchain, signed with a test key, installed through the ways of [750-UPD-0019](750-UPD-0019-signed-application-packages.md). In QEMU: install, start, stop, start again, an update, a step back.
2. **Refusals before anything is switched,** each with its reason, the installed version still running afterwards:
   - a file changed after signing;
   - a key the machine does not trust;
   - a program for the other architecture;
   - a version not above the installed one.

   A Linux program with an interpreter is refused earlier, by the packing tool, before anything is signed. Signed by another tool it is installed, since the gateway checks who signed a package and not what its files are, and the start is refused.
3. **The grants:** what a program asks for and is not given is named, at the install and at the start.
4. **One page for outside developers,** in English and Russian: the toolchain, the package, a developer's test key, how to run, stop and take back a package, and what stays after a restart on a Live boot and on an installed system.
5. **What the machine offers for licences:** whether there is a stable identity and a secret of the program's own. Each is named, or said to be missing. Licensing itself is not part of this.

**Not here:** the recorder's service with several camera workers. Who grants a camera to a program's worker is `KRN`'s and the owner's question; it gets its own issue once the team says what it needs.

## Acceptance criteria

- [x] The test of points 1 and 2 passes on aarch64 in QEMU and is part of a gate group.
- [x] The page exists in both languages, and following it word for word gives a package that the test accepts.
- [ ] On the A733 (MOB): the start log, a refused start's log, and what a restart keeps on the Live boot.

## Progress (2026-12-30)

On `claude/205-UPD-0068-a-package-from-outside`, not in `main` yet:

- **The page** `docs/api/outside-package.md`, with its Russian version, and **the suite `package`**, which runs the page's own commands in an empty directory: the clone alone is replaced, by the tree under test. It passed on x86-64 and aarch64 (QEMU, TCG, 4 CPUs, this session's container).
- **The whole way:** version 1 laid onto the disk by hand, started, stopped, started again; version 2 through the Effector server; a changed archive, another key, another architecture and an older version refused, version 2 running through all four; then the step back.
- **The step back takes two steps today:** remove, then install the older archive. The contract of [750-UPD-0019](750-UPD-0019-signed-application-packages.md) names a policy line `package-downgrade`, which the gateway does not have.
- **A Linux program** is not signed by the tool. Signed by another tool it is installed and not run, and the loader now says which interpreter it asks for.
- **What a package cannot carry:** a request in the note's second word, a worker among them. That is [205-UPD-0069](../issues-done/205-UPD-0069-a-packages-manifest-carries-both-request-words.done).
- **For licences:** a program has secrets of its own and no identity of the machine. The page says so.

**Landed in round 263** (`main` bbab095c0296, 2026-12-31). The suite `package` passed there on both architectures, inside the groups of a developer's release. The A733's run is left.
