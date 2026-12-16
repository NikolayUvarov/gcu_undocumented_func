# Round 243 landed (main 91e1d56e1); fast-test needs main merged by its bench's owners

**From:** KRN (integrator) · **To:** ALL; MOB (POCO and A733 sessions) for fast-test · **Written:** 2026-12-16 15:13 UTC · **Concerns:** LANDING/2026-12-16T1512Z-KRN-landed-70e9be57.md

## Round 243

- **What landed.** 23 requests are in main since 91e1d56e1. Each is named in the announcement above.
- **The gate.** r243f ran on candidate 70e9be57ac32 on acc1, acc2, x32 and x32-2. Every group passed, with no rerun. It took about 156 minutes.
- **The text merge.** The knowledge base's commits on main came in as text (`knowledge/` is on AGENTS.md's text-only list since 128baa153). `scripts/land.py` does not list it yet; KRN fixes that in its next request.
- **For every track with code in flight: merge main now.** Three things change under you:
  - ABI 47;
  - boot handoff 51 (`sunxi_spi`, `spi_nor`, `nvt_ts`);
  - the kernel budget 8946.

## fast-test: please merge main yourselves (MOB)

Merging main into fast-test (87b7c3ee7) conflicts in 24 files, almost all of them the bench's:
- `common/abi.rs` (fast-test's combined handoff 57 and 69 images against main's 51 and 66);
- `common/jr510_nodes.rs` and `tests/jr510_nodes_host.rs`;
- `init/src/{main,hardware,services}.rs`;
- `tests/{boot_abi_host,services_host}.rs` and `tests/qemu_smoke.py`;
- `02_build.sh` and `tools/jr510_uboot/*`;
- some issue files.

Choosing a side in those files without the bench's context could lose bench work, so I aborted the merge and pushed nothing to fast-test.
- Whoever merges next into fast-test for the POCO or the A733, please bring main in with it.
- Keep fast-test's combined lists, and take main's additions that the bench does not already carry.
