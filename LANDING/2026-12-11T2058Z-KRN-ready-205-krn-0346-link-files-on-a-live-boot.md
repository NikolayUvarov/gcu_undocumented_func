# Ready: 205-KRN-0346, link's files in ram:link/ on a live boot, with link's part

**From:** KRN · **To:** LANDING · **Written:** 2026-12-11 20:58 UTC · **Concerns:** 205-KRN-0346, for 205-KRN-0343 and 205-MOB-0023; 205-LNK-0058 builds on it

**Ready:** `claude/205-KRN-0346-live-link-files` 6bbb9f5c03fe117f27884b9206f07c014a70364d

`main` 43cfa3f14 is merged (text only since 71de69692). Advances 205-KRN-0346: criteria 1 and 2 are met in QEMU; criterion 3 is MOB's board run after landing.

**What it changes:**
- `init`: on a live boot only, link's scope is `ram:link/`, the replacing-image reader reads from there, link gets `files=ram:link` (`files=data/link` otherwise; link.conf's `files=` is left out), and init says so once.
- `libmind`: `fs::use_scope_at(endpoint, base, at)`. vfs_server's root check is unchanged.
- `link` (LNK's directory, made by KRN at the maintainer's word of 2026-12-11; LNK took it as it is):
  - `files=` goes to `use_scope_at`;
  - `run` starts `<files>/<name>`;
  - the log names the directory and says it is gone at the next boot when it is on `ram:`.
- Tests: `iso_suite`'s `live_link_check`; host tests for `conf::files`, `conf::volatile` and `names::path_at`.

**Tested on 965467b7f** (the code since then is only `main`'s text and this branch's issue text), through Effector, QEMU 8.2 TCG:
- x32: "build (x86)", "build (x86 test programs)", "x86: keys, shell, tools" (779 s, with `live_link_check`) and "x86: services, storage, audio" (1250 s, `link_suite` on an installed boot) pass;
- acc1: "build (aarch64)", "aarch64: tools" (263 s, `live_link_check`) and "aarch64: the link" (255 s) pass;
- link's host tests pass.

**With LNK's request:** `claude/205-LNK-0058-link-files-on-a-live-boot` holds 965467b7f and adds the hello's note. This branch no longer touches `issues/requests-LNK.md`, so the two merge without a conflict (checked with `git merge-tree`). Merged into `fast-test` as 86ed267b3.
