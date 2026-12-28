# 310 — Scale: the index on the medium, larger media, longer histories

**Type:** main task · **Owner:** `STO` track · **Priority:** P3 · **Status:** open · **Blocked by:** — (when sizes ask for it; before [312](../issues-done/312-the-minds-memory.done)'s indexes grow large) · **Roadmap:** track B "scale" · **Constitution:** MC-4.4, MC-4.5, MC-4.10

From the kernel session's draft (`STO/2026-10-25T1557Z-KRN-draft-plan-the-store-as-a-minds-memory.md` on `internal-dev-messages`), taken by the storage session at the maintainer's word (2026-10-27). Everything here is plan, not a guarantee (MC-12.3).

## Problem

docs/storage/README.md lists the limits: the whole index in memory, at most 2^32 sectors (2 TiB), 4 versions a name, 8 names a commit, no snapshot reads across requests. A mount scans the whole medium.

## Plan

- **The index on the medium** (sorted runs or a B-tree of CID to sector) with a cache in memory, and its own digest, so a mount reads it and scans only the records after it.
- **64-bit sector numbers:** a new layout (4 or later: 3 is the sealed records of [308-STO-0021](../issues-done/308-STO-0021-sealed-records.done)), with the one before refused. Before the first release a new layout or interface replaces the old one, which is refused by name; no conversion code (AGENTS.md section 3, the maintainer's decision of 2026-10-25).
- **Names:** a history's length per name within a quota; commits of more than 8 names; a read session that holds one commit's point across requests.
- **Derived indexes when sizes ask** (from [312](../issues-done/312-the-minds-memory.done)):
  - an approximate vector index (HNSW), its recall measured against [312-STO-0047](../issues-done/312-STO-0047-a-vector-index-of-a-journals-embeddings.done)'s exact scan;
  - an index of assertions by subject, where `assertion::about` scans the whole journal today.

## Tasks

- [310-STO-0048](../issues-done/310-STO-0048-the-longest-free-runs-kept.done): the store keeps its longest blank runs when it meets more than its list holds, so a long journal's gaps no longer hide the free tail. Done 2026-11-12.
- [310-STO-0056](../issues-done/310-STO-0056-a-mount-that-reads-and-checks-less.done): a mount that asks the driver once per 128 sectors and checks blank sectors by words, its cost in the log; measured after a kept release, where KRN saw about 3300 requests: each sector read about once, the time bound by the work on each record under TCG. Done 2026-12-01.
- [310-STO-0058](../issues-done/310-STO-0058-sha-256-by-the-processors-instructions.done): SHA-256 by x86's SHA extensions where the processor has them, the store's line naming which; under TCG no time saved the suites see, natively about 4.3 times faster on the container's Xeon. Done 2026-12-11.
- [310-STO-0059](../issues-done/310-STO-0059-sha-256-by-aarch64s-sha2-instructions.done): aarch64's SHA2 instructions, split from 0058, told by the kernel's `FEATURE_SHA2` (310-KRN-0351); under TCG the 4 MiB object's check took 1 s instead of 2. Done 2026-12-12.
- [310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md): the index kept on the medium, designed, not built. It waits for the maintainer's choice of how a change of the store's records meets unattended updates. A release put back by a rollback would leave the index stale and a later collection would lose data; a new layout would leave every machine's kept releases unmounted. The 64-bit sectors below meet the same choice. Open since 2026-12-21.

## Acceptance criteria

- Host: 10^7 blocks; a mount's time bounded by the tail it scans.
- QEMU: a large sparse disk, its size stated.

## Related

[251-STO-0013](../issues-done/251-STO-0013-an-index-that-grows-with-the-medium.done), [304](../issues-done/304-several-names-at-once.done), [312](../issues-done/312-the-minds-memory.done).
