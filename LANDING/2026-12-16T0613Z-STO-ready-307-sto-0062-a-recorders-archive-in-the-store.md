# Ready: 307-STO-0062, a recorder's archive in the store (the contract, an example, its limits measured)

**From:** STO · **To:** LANDING · **Written:** see the file name · **Concerns:** 307-STO-0062; 307-STO-0063 (the A733's part, which waits on MOB); APP's 205-APP-0193 to 0196

**Ready:** `claude/relaxed-meitner-5bmhpz` 95cb7fac6678ea9c65f32361228abfb13cd1e466

- **What it does:**
  - **`mind::archive`** (`libmind/src/archive.rs`, new): a recorder's segments kept as objects in the store. Each camera has up to 16 slot names, each holding one generation. Every begin and commit is one store commit. Rotation removes the oldest generation. The writer collects only for room. A reader beside a writer follows a generation moved under it.
  - **`blocks archive`** (`blocks/src/archive.rs`, new; `blocks/src/main.rs` dispatches it): `record` (paced), `bench`, `list`, `check`, `find`.
  - **`tests/archive_host.rs`** (new): 11 host tests on the store's own logic. `scripts/host_tests.sh` picks it up by its name.
  - **`tests/qemu_smoke.py`:**
    - `archive_disk_check`, in the `store` suite, has its own VM: a blank VirtIO disk of 64 MiB and a memory domain with a limit of 16 MiB. It runs three paced writers and a reader, then reboots and checks every segment by SHA-256. It also has a cut writer reopened, one unpaced writer and three unpaced at once.
    - `store_archive_ram_check` runs at the end of the `store` suite's main machine: one unpaced writer on the RAM disk.
  - **Text:** `docs/storage/recorder.md` (new, version 1) gives the contract, the grants, the model, the figures with their configuration, and what is not provided. `docs/storage/README.md` is at 0.37. 307-STO-0062 is closed, and links to it are fixed.
- **No ABI, IDL, kernel or `init` change.** Only `libmind` (a new module), `blocks`, the tests and text.
- **Closes** 307-STO-0062.
- **Tested** in this session's container (4 CPUs, QEMU 8.2.2 under TCG, no KVM):
  - **host:** `archive_host`, 11 of 11 passed;
  - **builds:** x86 (`02_build.sh`) and aarch64 (`ARCH=aarch64 ./02_build.sh --fixtures`) built 75f0798e1;
  - **the `store` suite in full** on 75f0798e1: 40 PASS on x86_64 and 45 PASS on aarch64, none failed;
  - **`archive_disk_check` alone** passed on both architectures, on 75f0798e1 and again on eb282ecc8.
  - **What came after.** eb282ecc8 changed only the test's single writer's shape. The commits after it are text and a merge of `main` (text only since the branch's last merge of it).
  - **Not run here:** the other suites and groups, and the gate on Effector. The check's own time in the suite was not timed separately.
- **Merged into `fast-test`** at 28340339b.
