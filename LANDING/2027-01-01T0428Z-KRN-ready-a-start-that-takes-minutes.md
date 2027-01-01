# KRN to LANDING: a program that is read for minutes starts

**Ready:** `claude/000-KRN-0488-a-start-that-takes-minutes` 74987cf1be03

**Written:** 2027-01-01 04:28 UTC · for the round after 2027-01-01 19:00 UTC

**Closes** 000-KRN-0488 (asked by APP). `vfs_server` keeps a scope that nobody took up for 10 minutes instead of one, and makes room where its places are all taken; the loader says what ended while it read a program; `link` names the program it started to `vfs_server`, so the files' client it lent ends with it (LNK agreed to these six lines, 2027-01-01). No system call and no `.wit` interface changes.

**Tested** (trial trees of 2027-01-01, no gate):
- host: `tests/vfs_unused_host.rs`;
- with `link`'s part, c8b45eb50b: "x86: services, storage, audio", "x86: the cable with no words", "x86: the communication clients and the agents" on acc-1; "aarch64: the link", "aarch64: an update through the link", "aarch64: the cable with no words" and the two groups of git, builds and portable programs on x32-128, all passed. The first of them had failed on 0308d91da3, without that part;
- before it, 0308d91da3: "x86: files and block writes", "x86: the editor, tables and readers", "x86: keys, shell, tools", "aarch64: programs, shell and four CPUs" passed.

`storefs` has the same minute: asked of STO in `issues/requests-STO.md`.
