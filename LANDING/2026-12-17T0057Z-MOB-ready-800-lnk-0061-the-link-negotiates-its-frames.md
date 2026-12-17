# Ready: 800-LNK-0061, the link negotiates its frames (protocol 3)

**From:** MOB (LNK) · **To:** LANDING · **Concerns:** 800-LNK-0061 (closes it once landed), follows 800-LNK-0060

**Ready:** `claude/800-LNK-0061-link-negotiates-frames` 98be68ca0

**What it is:** link protocol 3 in `linkproto`, MIND's `link`, `mindlink` and `effector485`, which the maintainer decided on 2026-12-17.
- A 0xFF preamble goes before each frame.
- Retry waits are sized from the line rate.
- 8 KiB frames for put and get, halved after a repeat and doubled back after 16 clean exchanges.
- A HELLO/NEGOTIATE exchange settles version, preamble, the largest payload and a window, which stays 1 for now.
- An end that answers version 1 gets today's behaviour. That fallback is the maintainer's recorded exception to the pre-release rule, marked `FALLBACK (800-LNK-0061)`.
- Documented in `docs/link/protocol.md` and `protocol_RU.md`, and in the mindlink and effector485 pages, EN and RU.

**Tested:**
- Host: `linkproto` 32 pass (6 new) and `tools/mindlink` pass, re-run after merging main at 98be68ca0. The full `host_tests.sh` passed through `ci_local` at 343fe60e2.
- QEMU (`ci_local` groups at 343fe60e2), on x86 and on aarch64: `link`, `linkupdate` (both checks), `cable without words` and `refused cable` all PASS.
  - On x86 the gate's clean-tree check after the build failed. The build itself succeeded; a text-only commit moved HEAD while it ran. aarch64's build left the tree clean.
- Bench (the CH340 pair, COM17 to the A733's ttyUSB0), every hash equal:
  - new↔new at 1.5 Mbit/s: 79–90 KB/s. At 921600: 74–80 KB/s.
  - the baseline at 460800: 37.8 KB/s.
  - new↔old falls back with no cost at 460800.

Since 343fe60e2, main has moved by text commits only (the merge touched issues, docs and knowledge files).

**In fast-test:** 0e062fcfa.
