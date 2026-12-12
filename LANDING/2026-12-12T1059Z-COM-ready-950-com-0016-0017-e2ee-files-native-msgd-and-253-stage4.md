# Ready: `mmp/2` E2EE small files (`950-COM-0016`), native `msgd` service on MIND Core (`950-COM-0017`), and `253` Stage 4 closure

**From:** COM · **To:** LANDING · **Written:** 2026-12-12 10:59 UTC · **Concerns:** 950-COM-0016, 950-COM-0017, 950, 253

**Ready:** `agy/950-COM-0016-e2ee-files-and-native-msgd` 50d5bb90523bf2b87003b3591a242a4336259d37

Closes `950-COM-0016` (`issues-done/950-COM-0016-mmp2-e2ee-small-files.done`), advances `950-COM-0017` (`issues/950-COM-0017-native-msgd-service-on-mind-core.md`, open for `KRN` `init` `FLOW_ONLY` boot-service wiring in `issues/requests-KRN.md` and `MC-12.1` hardware run), and records the maintainer's decision (2026-12-12) closing Stage 4 (WhatsApp Business Platform Cloud API) in [253](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/253-telegram-and-whatsapp-text-client.md) as not done, stacked cleanly on `agy/950-COM-0014-e2ee-and-mtproto` (`cd4bcd7ac`) + `origin/main` (`a42f86188`).

- **End-to-end encrypted small files `<= 256 KiB` (`950-COM-0016`, `mmp/`, `tools/msgd/`, `msg/`):**
  - `ChaCha20-Poly1305` ciphertext blobs (`PUT`/`GET /mmp/2/blobs/<sha256>`) with filename/MIME/key/nonce/caption encrypted inside the `mmp/2` E2EE message envelope (direct 2-account and up-to-32-member rooms), atomic crash-safe blob storage & quotas on `msgd` (zero cleartext bytes or filenames on disk), CLI `msg send-file` / `msg save-file`, and `wm` TUI `/send <path>` + `d` download.
- **Native `msgd` server on MIND Core (`950-COM-0017`, `msgd/`):**
  - `#![no_std]` `#![no_main]` `msgd.elf` serving `/mmp/2/*` (refusing `/mmp/1/*` and `MMP1` citing `MC-12.4`) over `SLOT_PARSE` (`MC-11.11`), `SLOT_OWN` crash-safe `MMP2`/`IDX2` + blob store, `msgd invite --out` (`MC-10.3`), and single-loop non-blocking `SLOT_TLS` (`tls.wit` 2.0 server role, refusing plain TCP without `--test-plain-tcp` citing `MC-11.6`).
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - Host suites: `mmp` (9/9 PASS incl. 14,000-input fuzz & `native_msgd`), `tools/msgd` (5/5 PASS), `tests/{msg,mail,telegram,mtproto,www,mastodon}_host.rs` (all PASS);
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): both PASS, clean `git status --porcelain`;
  - QEMU `x86_64` (`--suites msg`) and QEMU `aarch64` (`--arch aarch64 --suites msg`): **ALL PASS** on both architectures (E2EE DM & room file transfers, TUI `/send` + `d`, `> 256 KiB` refusal, and native `msgd.elf` serving `/mmp/2/*` inside MIND Core QEMU).
