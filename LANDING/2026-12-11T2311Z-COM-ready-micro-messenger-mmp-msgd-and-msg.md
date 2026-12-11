# Ready: our own micro-messenger `mmp/1`, host server `tools/msgd` and console client `msg` (`950-COM-0001..0003`)

**From:** COM · **To:** LANDING · **Written:** 2026-12-11 23:11 UTC · **Concerns:** 950-COM-0001, 950-COM-0002, 950-COM-0003, 950

**Ready:** `agy/COM-clients` c08a12157fc5bc5f2ece29560c9faf34135036e2

Closes `950-COM-0001` (`issues-done/950-COM-0001-mmp-protocol-crate.done`) and `950-COM-0002` (`issues-done/950-COM-0002-msgd-server.done`), and advances `950-COM-0003` (`msg/`, kept open with `## Progress` for the named real-machine run under MC-12.1) and main task [950](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/950-our-own-micro-messenger.md). Reuses existing pinned crates (zero `THIRD_PARTY.md` changes needed).

- **`mmp/` (`950-COM-0001`, `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`):**
  - Shared `mmp/1` wire types, strict JSON/SSE/`parse.wit` flat-token codecs, 4096-byte UTF-8 message limit, 32-member room limit, Ed25519 challenge-response signing, client-ID idempotency (`MC-6.6`), and explicit refusal by name of non-`mmp/1` versions (`MC-12.4`).
- **`tools/msgd/` & `docs/communications/msgd{,_RU}.md` (`950-COM-0002`):**
  - Linux TLS 1.3 host server with invite-gated registration, Ed25519 challenge sessions, crash-safe append-only per-conversation `.log`/`.idx` + `meta.log` store, server-ordered sequence numbers, SSE + long-poll `/mmp/1/events`, per-account rate/byte/session limits, 30-day post-delivery / 45-day offline retention, and audit logs recording zero message plaintext or tokens (`MC-10.2`, `MC-10.3`), with plain Stage 1 non-E2EE disclosure (`MC-12.3`).
- **`msg/` MIND Core console client (`950-COM-0003`):**
  - `register`, `send` (args or `-` stdin), `read [--follow]`, `contacts`, `add`, `rooms`, `wait`; minimal authority (`BADGE_TLS_NO_DEVICE`, flow grant for server host:port only `MC-11.6`, own data directory `000-KRN-0170`, Ed25519 private key in `keystore` `000-NET-0045`, untrusted server JSON parsed via `SLOT_PARSE` `MC-11.11`, control-char output sanitization `MC-11.5`).
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `mmp` host tests: 6/6 PASS (including 10,000 random/mutated inputs + 4,000 fuzzed flat-token trees) + `x86_64-unknown-none` and `aarch64-unknown-none-softfloat` `no_std` builds PASS;
  - `tools/msgd` host tests: 3/3 PASS (including crash-cut recovery cutting `.log`, `.idx` and `meta.log` at every single byte offset, idempotency, rate limits, TLS 1.3 SSE & long-poll, zero plaintext in `audit.log`);
  - `tests/msg_host.rs`: 3/3 PASS (wired into `scripts/host_tests.sh` alongside `mmp` and `tools/msgd`);
  - `./02_build.sh` (`x86_64`, 140 files signed) and `ARCH=aarch64 ./02_build.sh` (`aarch64`, 135 files signed): both PASS, `git status --porcelain` clean;
  - `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --suites msg` (`x86_64`) and `python3 tests/qemu_smoke.py --arch aarch64 --suites msg` (`aarch64`): **BOTH PASS** end-to-end against real `tools/msgd` over TLS 1.3 (two accounts + `#lab` room, offline delivery, idempotent duplicate send, `msg wait` & `msg read --follow` over SSE, delivered/read marks, >4096B / ungranted-host / untrusted-CA / wrong-SPKI refusals, and zero plaintext in `msgd`'s `audit.log`).
