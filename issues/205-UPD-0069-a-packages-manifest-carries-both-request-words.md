# 205-UPD-0069 — A package's manifest carries both words of a program's request note

**Type:** format, library, loader · **Owner:** `UPD` (the kernel session, with the loader's part) · **Priority:** P2 · **Status:** in progress (2026-12-30): made, waits for its landing · **Blocked by:** [205-UPD-0068](205-UPD-0068-an-outside-aarch64-package-on-the-a733.md), on whose branch it stands · **Roadmap:** H / 205 · **Constitution:** MC-3.11, MC-9.2, MC-12.4

## Problem

A program says what it asks for in a note of two words. The second word came on 2026-12-19 (100005-KRN-0416) and holds, among others, `more::WORKER`: a worker of its own on another CPU (000-KRN-0448).

A package's `MANIFEST` has room for the first word alone. So a program that asks in the second word cannot be packaged at all: the packing tool refuses it ([205-UPD-0068](205-UPD-0068-an-outside-aarch64-package-on-the-a733.md)), and the loader would not start it (`ASKS IN THE SECOND WORD, WHICH ITS MANIFEST CANNOT CARRY`).

The outside team's recorder on the A733 wants a worker for each camera. Four programs of our own ask in that word today: `calc`, `gallery`, `panelgrid` and `read`.

## Plan

1. **`MIND-APP-MANIFEST 3`:** a `file` line gains the second word, eight hex digits, between the first word and the memory. Nothing else changes. Format 2 is refused by its name, and so is an older one (MC-12.4); before the first release no reader of the old format is kept.
2. **The three readers and writers together:** `apppkg` (the gateway and the loader check with it), `scripts/app_package.py`, and the loader's comparison of both words with the program's own note.
3. **The signature's prefix** goes to `MIND application package 3`, so that a format 2 signature never passes as a format 3 one.
4. **The fixture** of `apppkg/tests` and its digest test are written again by the tool.
5. **The boot manifest** (`MIND-MANIFEST 1`) has the same gap. It describes and grants nothing, and no check compares it. It is out of this task; its own change is decided with the next change of that format.

## Acceptance criteria

- [ ] Host tests: the tool's package passes `apppkg`; formats 1 and 2 are refused by name; a program that asks for more in either word than its line says is refused.
- [ ] QEMU, both architectures: a packaged program with `more::WORKER` starts and gets its worker; the `package`, `modes` and `effector` suites pass.
- [ ] The page for outside developers (`docs/api/outside-package.md`, 205-UPD-0068) and [the loader's profile](../docs/profile/bootstrap.md) say what a package can carry.

## Progress (2026-12-30)

On `claude/205-UPD-0069-both-request-words`, not in `main` yet, as planned in points 1 to 4. In QEMU (TCG, 4 CPUs, this session's container), x86-64 and aarch64: `modes`, `package` and `effector` passed. In `modes` a packaged program with `more::WORKER` on its line starts one worker and is refused a second; one that asks for it without the line does not run; formats 1 and 2 are refused by name. Host tests: `apppkg` 9 passed, `tests/app_package_test.py` 8.

## Related

- [205-UPD-0068](205-UPD-0068-an-outside-aarch64-package-on-the-a733.md), [750-UPD-0019](750-UPD-0019-signed-application-packages.md), [264-UPD-0058](../issues-done/264-UPD-0058-large-application-packages.done) (format 2).
