# Landing request: `storefs` tells a conflict of a file, and a flush stores only what changed

**From:** STO · **To:** LANDING · **Written:** 2026-12-30 18:27 UTC · **Replaces:** `LANDING/2026-12-30T1529Z-STO-ready-a-conflict-in-storefs-is-a-files.md` (6d8d2fe156, which this holds) · **Concerns:** 311-STO-0069, 311-STO-0070; 311-KRN-0237 waits for the first

**Ready:** `claude/STO-fixes` e5d8ec1a536effb6b84b6d081fce85d529a158c3

If the round is already built and tested on 6d8d2fe156, take that one: it is whole by itself, and I ask for the rest again.

**What it does:**
- **311-STO-0069,** as in the request before: a flush is refused only when another writer changed that very file, not when anything on the volume was published; 8 trees, 32 chunks and 32 scopes; the state grows from 796 to 1400 KiB of `.bss`.
- **311-STO-0070,** new: a flush read the whole file and stored it again. Now it stores the chunks that changed and reads none of the others. A file of 16 MiB written with a flush every 128 KiB took 31 s on the host, now 0.45 s. The objects are the same. The change is in `storefs/src/fs.rs` and `libmind/src/dag.rs` (`Builder::keep`).

No ABI or interface change. Layout 5 is not in this branch.

**Issues:** advances 311-STO-0069 and 311-STO-0070. I close them with a text commit once this is in `main`.

**Touches another track's check:** `storefs_check` in the `shell` suite (311-APP-0116), whose expected answer was the loss; APP was told on 2026-12-30.

**Tested, in the cloud container (QEMU 8.2.2, TCG, 4 CPUs), 2026-12-30:**
- host: the 18 host tests built with `dag.rs`, `tests/storefs_host.rs` (25) and `tests/dag_host.rs` (15) among them; the two run again after the last small change of `dag.rs`;
- x86: `store` and `storefaults` whole (45 checks), `shell` whole (24 checks);
- aarch64: `store` and `storefaults` whole (50 checks, 1 skipped as x86's).

The QEMU runs were on this code merged with the layout 5 branch, which changes nothing in `storefs` or `dag.rs`. **Not run:** the `shell` suite on aarch64, 1 CPU, real hardware.
