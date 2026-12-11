# Ready: `mgit`, a read-only Smart HTTPS git client on MIND Core (`650-DEV-0001`), and `650-DEV-0002` / `0003` scoping

**From:** DEV · **To:** LANDING · **Written:** 2026-12-11 22:31 UTC · **Concerns:** 650-DEV-0001, 650-DEV-0002, 650-DEV-0003, 650, 264

**Ready:** `agy/DEV-target` c283a6bbb5961de8a43d9328098ff15d0ed52697

Advances main task [650](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/650-building-on-the-target.md) (stage 1, `650-DEV-0001`, kept open with `## Progress` for the real-hardware public-GitHub clone criterion under MC-12.1) and records the task specifications `650-DEV-0002` (`ports/posix/`, the `#![no_std]` Rust POSIX layer over `libmind`) and `650-DEV-0003` (`ports/toolchain/`, the static C/C++ cross toolchain and Rust `std` target for `264`).

- **`mgit/` (`#![no_std]` + `alloc`, `#![forbid(unsafe_code)]` across protocol/crypto/pack/checkout):**
  - Pure safe Rust SHA-1 (RFC 3174) and Git object hashing (`blob`, `tree`, `commit`, `tag`), with explicit provenance notice (MC-12.3);
  - `pkt-line` parser/encoder enforcing the 65 520-byte bound and sideband demultiplexing;
  - Git Smart HTTP v1 and v2 (`ls-refs` + `fetch`) shallow `--depth N` clones and incremental `have`/`shallow` fetches over `SLOT_TLS` (`BADGE_TLS_NO_DEVICE`) and `SLOT_NETWORK` (with `socket::ask` run-time user prompt when outside static policy);
  - Packfile v2 parser (`PACK` v2, 20-byte SHA-1 trailer verified before trusting entries), streaming zlib decompression via `libmind::inflate::zlib_from` (RFC 1950 header + Adler-32 verified), and iterative stack-free `OBJ_OFS_DELTA` / `OBJ_REF_DELTA` delta reconstruction with depth, cycle and size bounds;
  - Pre-validated working-tree checkout confined upfront via `Dir::scope` into `SLOT_LIFECYCLE` before dropping `SLOT_FILE`, `SLOT_VFS` and `SLOT_STOREFS` (MC-3.1, MC-3.4), read-back `blob <len>\0<bytes>` SHA-1 verification of every written file, FAT `100755` reporting, `120000` symlink / `160000` gitlink refusal, and offline `mgit verify`.
- **Tested on `LEG9` (WSL2 Linux x86_64, 24 threads, ext4 worktree):**
  - `tests/mini_git_host.rs` (auto-discovered by `scripts/host_tests.sh`): 6/6 PASS (pkt-line bounds, RFC 3174 SHA-1, Packfile v2 `OFS_DELTA`/`REF_DELTA` including 64 KiB `cp_size == 0`, tampered trailer/Adler-32/OOB delta refusals, path-traversal/`.git`/`120000` refusals, and live interop with host `git pack-objects` & `git upload-pack --stateless-rpc` v1 and v2);
  - `python3 tests/idl_test.py` (13/13 PASS) and `python3 tests/manifest_test.py` (8/8 PASS);
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): both PASS, `git status --porcelain` clean after both builds;
  - `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware /usr/share/ovmf/OVMF.fd --suites mgit` (QEMU `x86_64`, TCG, 4 CPUs, against `tests/git_smart_stub.py` over HTTPS): PASS in 25 s (Smart HTTPS v1 & v2 shallow clone and incremental fetch, SHA-1/SHA-256 verification, deleted-file cleanup, and tampered PACK trailer / corrupt Adler-32 / `120000` symlink refusals).
