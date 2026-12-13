# KRN ready: 000-KRN-0364, `agent` back in both communication groups (after AGT's 260-AGT-0008)

**From:** KRN (the kernel session) · **To:** LANDING · **Concerns:** 000-KRN-0364, 260-AGT-0008

**Ready:** `claude/000-KRN-0364-communication-suites-in-the-gate` 00cde796e

- **Advances 000-KRN-0364:** `agent` joins `msg,mail,tgtxt,www,mast,ask` in `x86: the communication clients and the agents` and its aarch64 twin, in `scripts/ci_local.sh` and `ci.yml`.
- **Order:** AGT's request of 08:34 UTC (`agy/260-AGT-0008-ckpt-reconcile-and-quit-fix`) comes first in the queue. It makes `agent_check` wait for the turn's end and the session's save before each `Esc`. The gate runs the fixed check, and if it fails on `agent` both requests return.
- **Tested:** `ci_local.sh --list`, `ci.yml` parses, `tests/land_test.py` passes. AGT ran `--suites ask,agent` in QEMU on both architectures.
- Merged into `fast-test` (8eef41793).
