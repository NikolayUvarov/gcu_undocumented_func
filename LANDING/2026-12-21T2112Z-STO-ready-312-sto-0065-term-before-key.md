# STO ready: 312-STO-0065, a domain's records between its term record and its key record opened at a mount

**Ready:** `claude/relaxed-meitner-5bmhpz` b5f2871d6

**Closes:** [312-STO-0065](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/relaxed-meitner-5bmhpz/issues-done/312-STO-0065-a-domains-records-before-its-key-record-and-after-its-term-record.done) (P1).

**What it fixes.** A term record met before its domain's key record made the domain known to a mount without its key. The domain's records met between the two were then opened with no key, counted corrupt, and freed by the next collection. They now wait for the key record, as any record met before it does. Layout 4 is unchanged.

**Only this commit.** The branch goes on past it with 310-STO-0064 (layout 5, the kept index), which is not for landing until UPD's guard against an unattended update that changes the store's layout is in a release. Please merge b5f2871d6 alone.

**Tested** on b5f2871d6, in this session's container (4 CPUs, no KVM, QEMU 8.2.2 under TCG):
- host: `tests/blockstore_host.rs` 108 passed, 1 ignored. The new test `a_domains_records_between_its_term_record_and_its_key_record_are_opened_at_a_mount` fails without the fix (`(Err(NotFound), 1)`). The other host tests that build `store.rs` pass: archive, assertion, car, checkpoint, index, journal, model_object, peer, storefs, vector, worktree;
- `blockstore` built for x86_64-unknown-none;
- x86: `./02_build.sh` (exit 0), then `tests/qemu_smoke.py --cpus 4 --suites store,storefaults`: 44 PASS, exit 0, about 23 min. A first run failed in the refused-flush check only: the `refuse-flush-test` build of `virtio_blk` that `qemu_smoke.py` takes from `$TMPDIR` was from 2026-12-12 and exited at its start; rebuilt from this tree (`scripts/x86_fixtures.sh`'s line), the whole run passed.
- Merged into `fast-test` alone (531fcfd20e), without the layout-5 commits after it.

Not run: aarch64 (the change is in `store.rs`'s logic alone, no architecture code).
