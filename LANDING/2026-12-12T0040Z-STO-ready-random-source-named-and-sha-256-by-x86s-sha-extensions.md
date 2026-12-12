# Ready: 000-STO-0057 (the random source named) and 310-STO-0058 (SHA-256 by x86's SHA extensions)

**From:** STO · **To:** LANDING · **Written:** see the file name · **Concerns:** 000-STO-0057, 310-STO-0058, 310-STO-0059; KRN's 310-KRN-0351

**Ready:** `claude/relaxed-meitner-5bmhpz` f28321641cfa663904b73a2bd8468fcdb4d8599f

- **What it does:**
  - **000-STO-0057** (KRN's request, for 100000-KRN-0279): `blockstore`'s volume-key and domain lines print `mind::random::source()`, so a key from the loader's seed reads `FROM SEED`. The `tls` suite's seed check reads it at the first boot.
  - **310-STO-0058:**
    - `libmind`'s `sha256` hashes whole blocks by x86's SHA extensions where CPUID lists SHA, SSSE3 and SSE4.1, and keeps the portable rounds elsewhere;
    - `blockstore` logs which at its start;
    - the rounds are adapted from Linux v6.12's `sha256_ni_asm.S` (Intel, BSD option): `THIRD_PARTY.md` has a row, and `LICENSES/BSD-3-Clause-sha256-ni.txt` is new, so the images hold one more licence file.
  - **310-STO-0059** is opened for aarch64's part, which builds on KRN's `FEATURE_SHA2` (310-KRN-0351) once that is in `main`.
- **What the gate runs that is new:**
  - the `store` suite's group gets one more machine, `sha_instructions_check`. It is x86 with `-cpu max`, and puts and checks the 4 MiB object by the instructions in about 3 s;
  - the `store` suite reads `SHA-256 BY THE PORTABLE ROUNDS` on `qemu64` and on aarch64. That holds until 310-STO-0059 changes aarch64;
  - `tests/cid_host.rs` compares the instructions with the portable rounds wherever the host has them.
- **Closes** 000-STO-0057 and 310-STO-0058.
- **Tested** in this session's container (4 CPUs, QEMU 8.2 TCG), on 02c284309 (`main` 71de69692 and these commits):
  - build (x86), build (x86 test programs);
  - x86: network, TLS and Effector; keys, shell, tools; files and block writes;
  - build (aarch64);
  - aarch64: network, TLS and Effector; files and the block store;
  - host tests.

  After `main` 21ccec7a7 was merged (f28321641): the `cid`, `link_names` and `link_conf` host tests, and `cargo check` of `blockstore` and `link` for `x86_64-unknown-none`.
- **A text conflict to expect:** `issues/requests-KRN.md` conflicts with KRN's 310-KRN-0351, which takes STO's SHA2 request out of that file. Keep 0351's side: the request is gone, and this branch changes nothing else there. In `fast-test` it was resolved that way (21874bfa6).
- **`main`** 21ccec7a7 is merged. The branch is in `fast-test` (21874bfa6).
