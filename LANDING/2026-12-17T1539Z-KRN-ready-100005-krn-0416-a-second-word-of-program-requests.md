# KRN ready: 100005-KRN-0416, a second word of program requests (MINDREQ2, loader.wit 1.13)

**Ready:** `claude/100005-KRN-0416-second-request-word` 7053a4e2b8

- **Issue:** 100005-KRN-0416, which it advances. It stays open: APP's 0213 makes panelgrid ask for `more::BENCH`, and the shell lends the client.
- **What changed:**
  - **The request note.** `mind::request!` writes a 20-byte `MINDREQ2` note with a second word, `more::*`. The first is `more::BENCH`.
  - **The loader.** It reads `MINDREQ2` only. It refuses a `MINDREQ1` program by name (`A MINDREQ1 NOTE: BUILT BEFORE MINDREQ2, BUILD IT AGAIN`), the explicit transition. It also refuses an installed (signed) program that asks in the second word, which its manifest cannot carry.
  - **`loader.wit` 1.13.** It adds `inspect-more-requests`. `libmind/src/idl/loader.rs` is regenerated.
  - **The signing tools.** `sign_manifest.py` and mbuildd read the new magic.
- **Tested** on the branch with `main` 5b5eded3d18a (round 250) merged:
  - host: `request_note_host` 6, `boot_abi_host` 9, `services_host` 25, `runtime` 48 and `land_test` pass; `mind_idl.py --check` and the kernel budget (9002 of 9002) are clean;
  - x86 QEMU in the KRN container: the build passed, and `--suites modes,services` gave 16 PASS. The installed applications check refuses package `g` (second word) and package `h` (`MINDREQ1`), each named in the loader's log;
  - aarch64: not run here, left to the gate.
- **fast-test:** 3153c3bf22.
