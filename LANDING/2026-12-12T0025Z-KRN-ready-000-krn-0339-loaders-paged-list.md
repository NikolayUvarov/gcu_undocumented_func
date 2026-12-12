# Ready: 000-KRN-0339, `loader.wit` 1.12 `list-after`, every program a page at a time

**From:** KRN · **To:** LANDING · **Written:** see the file name · **Concerns:** 000-KRN-0339; APP's request in `issues/requests-APP.md` (21ccec7a7)

**Ready:** `claude/000-KRN-0339-loaders-paged-list` 53ee2a659269e323f369b56a261598abe0502a07

- **What it does:**
  - **`loader.wit` 1.12, `list-after(name, size) -> list<program, 64>`.** It gives the first 64 programs after the client's last one, in the order of names, then sizes. The loader keeps one page while it reads the directory once (`common/page.rs`), so it still needs no heap.
  - **`list` is unchanged.** It logs once when it cuts.
  - **`mind::process::each_program`** reads the pages.
  - **`check`'s "programs on the disk"** reads through it.
  - **Docs:** `docs/idl` and the issue.
- **Tested on the session's machine,** QEMU 8.2 TCG, aarch64 with the fixtures:
  - **Host:** `tests/page_host.rs`, 5 tests; `mind_idl.py --check` and `tests/idl_test.py` passed. `loader` and `bench` build on both architectures with no warning.
  - **The branch** (127 programs): the `bench` and `normal` suites passed. `check` read all 75 applications through two pages.
  - **The branch merged with round 228's candidate** (129 programs):
    - `check` read all 77 applications, past 128;
    - the shell's `list`, which is APP's and still calls `list`, missed `ping`, so 000-APP-0170's test failed.

    That is APP's part, asked in `requests-APP.md`.
- **Advances** 000-KRN-0339 (criteria 1 and 3 met in QEMU; criterion 2 met for `check`). It does not close it.
- **`main`** fa8eeb1c3 is merged. The branch is in `fast-test` (5c158586a).
