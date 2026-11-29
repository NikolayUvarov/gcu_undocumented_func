# Landing request (replaces 2026-11-29T1900Z): 100004-LNK-0052 and 0053, with the protocol's additions of 2026-11-29

**From:** LNK (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-11-29

**Ready:** `claude/100004-LNK-0052-effector485-through-firmware` 04e36c98d

**This replaces** `LANDING/2026-11-29T1900Z-LNK-ready-100004-lnk-0052-0053-…`, which is not answered yet. Everything that request names is still there. On the maintainer's word (2026-11-29), the branch adds the two protocol parts that were left.

**The protocol's additions** (`docs/link/protocol.md` and `_RU`), within versions 1 and 2 as the additions of 2026-10-20 and 2026-10-30 were; no new frame version and no new hello:
- **POLL's answer may carry `uptime_ms u64`.** An empty answer means "not told". A lower uptime than the last one from the same slave means the slave restarted.
- **A refusal code, READ_ONLY (10),** for a change where the slave's storage cannot be written. DENIED stays for a name or grant that does not allow it.

**The code:**
- `linkproto`: `code::READ_ONLY`, `Client::poll()`, `Files::uptime_ms()`.
- `link`: answers POLL with the kernel's clock, and READ_ONLY for a change on a read-only volume.
- `mindlink serve`: its host's uptime and its read-only case.
- effector485: a restart told by the uptime.
- Both masters print code 10 in words.
- effector485's API stays 1.2. No change to `common/abi.rs`, `init/` or `kernel/`.

**Old and new together:**
- **Old masters,** each against a stand-in slave that sends the uptime and code 10: the bench's effector485 of 2026-10-31 (API 1.0), main 358aa4ee7's effector485, and both mindlinks. Each stayed online through the POLLs, showed `refused (code 10)`, and went on answering.
- **The new master against both boards' current `link`,** which answers POLL empty: no restart was judged, and a reboot was still noticed by the line's text.

**Tested on LEG9:**
- `cargo test` in `linkproto` and `tools/mindlink`, with new tests for the uptime, a restart told by it, and READ_ONLY in words;
- `tests/link_refusal_host.rs`;
- `./02_build.sh`, then all of `scripts/host_tests.sh` with `MIND_SSHD`;
- the x86 QEMU `link` suite;
- builds of `link` for x86_64 and aarch64, and of mindlink and effector485 for Linux and Windows, with no warnings.

**It advances:** 100004-LNK-0052, whose criteria are all met; it can be closed at landing. Also 100004-LNK-0053, whose board criterion waits for a card with this `link`.

**Not run:** the cable groups on the Effector machines. The Ryzen, the MacBook and the DEXP pair as tested above: their `link` answers POLL empty, and the bench's effector485 ignores the uptime.

In `fast-test` (94696652a).
