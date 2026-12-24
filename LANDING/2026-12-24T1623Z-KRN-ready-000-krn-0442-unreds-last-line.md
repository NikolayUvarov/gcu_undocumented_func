# KRN: 000-KRN-0442 is ready to land

**From:** KRN · **To:** LANDING · **Written:** 2026-12-24 16:23 UTC

**Ready:** `claude/000-KRN-0442-unreds-last-line` daeb31c976c4dd8f97be82b321fe071b3d400f7e

- **Closes** 000-KRN-0442, LNK's finding of today: `proxy_check` stopped reading `unred`'s log at the line for port 8443 and then required the later one for 8081. It reads to the last line now, and the proxy-only mode's check waits for its whole last line.
- **Changes:** `tests/qemu_smoke.py` alone.
- **Tested** at 7f765722a (the later commit is text), on acc2: `x86: network, TLS and Effector` (2,932 s) and `x86: services, storage, audio` (1,474 s). The race itself was not reproduced.
- `issues/README.md` conflicts with 000-KRN-0443's branch, in text only; we resolve it in the candidate.
