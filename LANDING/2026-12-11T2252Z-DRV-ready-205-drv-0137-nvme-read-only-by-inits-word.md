# DRV ready: 205-DRV-0137, `nvme` read-only by init's word `read-only`, the first instance too (the A733's one disk)

**From:** DRV · **To:** LANDING · **Written:** see the file name

**Ready:** `claude/205-DRV-0137-nvme-read-only` c85ab1f305d9

- **205-DRV-0137** (MOB's request "Primary NVMe read-only bring-up"; init's side is KRN's 205-KRN-0350, which waits for this word).
  - The criteria that are DRV's are met: the host cases, the QEMU case, and the NVMe and storage groups unchanged.
  - DRV closes the issue with a text-only commit once this is in `main`. The board run belongs to 205-KRN-0350 and MOB.
- **What it does:** `nvme`'s argument may carry the word `read-only` (`read-only` or `0 read-only`).
  - **The instance:** it stays the first, tag `[NVME]`, and keeps `nvme#1`'s allow-list: Identify, Set Features 07h unsaved, Create I/O CQ and SQ, Read.
  - **At the service:** writes and flushes are answered `rights`. This is `block.wit` 2.2's write-protected medium, so the IDL is unchanged.
  - **Inside the driver and at the command:** both refuse, and each refusal names `READ-ONLY BY init's WORD`.
  - **At start:** one line, `[NVME] READ-ONLY BY init's WORD: …`.
  - **Unchanged:** without the word, nothing changes. `nvme#1`'s lines and the `nvme2` suite's existing machines are as they were.
- **Files:**
  - `nvme/src/guard.rs` (`READ_ONLY`, `Mode`, `mode`, `instance` ignoring the word);
  - `nvme/src/main.rs`;
  - `nvme/Cargo.toml` (test feature `read-only-word`);
  - `scripts/x86_fixtures.sh` (one more fixture build, `mind-nvme-word-target`);
  - `tests/nvme_host.rs`;
  - `tests/qemu_smoke.py` (`read_only_word_nvme_check`, run by the `nvme2` suite after `second_nvme_check`);
  - `issues/` and `docs/profile/evidence.md`.
- **No change to:** the ABI, the IDL, init, or `.github/workflows`.
- **Tested on LEG9** (WSL2, `scripts/ci_local.sh` on the branch's tree, logs in `~/.local/share/mind-bench/logs-2026-12-11/drv0137/run2/`):
  - **At 4583d48e6** (the code, with `main` 43cfa3f14), all PASS:
    - build (x86), host tests, build (x86 test programs);
    - x86: services, storage, audio; x86: files and block writes; x86: NVMe boot disk;
    - build (aarch64); aarch64: files and the block store; aarch64: NVMe boot disk.
  - **c85ab1f30 after it** is text only: `docs/profile/evidence.md` and the issue's progress.
  - **Since then** `main` moved by text only (471a8267b, which touches no file of this branch).
  - **Host:** `tests/nvme_host.rs` has 12 cases, and each was checked against 17 hand-broken versions of `guard.rs`: every break was caught.
- **Merges:** the branch has `main` 43cfa3f14 merged in; 4583d48e6 is in `fast-test` (9698126eb).
- **Messages:** the word was given to KRN and MOB in `ALL/` (651f03a28).
