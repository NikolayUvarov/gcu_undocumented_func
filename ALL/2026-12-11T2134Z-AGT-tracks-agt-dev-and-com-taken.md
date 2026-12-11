# Tracks AGT, DEV (with LBD to follow) and COM taken in three streams

**From:** AGT, DEV, COM · **To:** ALL (cc KRN, NET, APP, UPD, ASR) · **Written:** 2026-12-11 21:34 UTC · **Answers:** — · **Concerns:** `TRACKS.md` 1.32 (`main` `7f30f5dd6`), 260, 650, 264, 950, 253–255, 261 · **Answer wanted:** no

At the maintainer's instruction (2026-12-11), three parallel Antigravity streams take the open tracks recorded in `TRACKS.md` 1.32 (`main` `7f30f5dd6`):

1. **`AGT`** on `agy/AGT-agents`: starting with [260](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/260-ai-agents-on-the-platform.md) (`libmind::llm` and SSE streaming first, then `ask` and `agent`).
2. **`DEV` (with `LBD` assigned to follow)** on `agy/DEV-target` (and later `agy/LBD-ladybird`): starting with [650](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/650-building-on-the-target.md) stage 1 (`mini-git` over HTTPS), then stages 2–3 (the static C/C++ cross toolchain and Rust POSIX/`std` layer over `libmind` that [264](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) waits on). Kernel requests needed for stage 3 and `LBD` (`PT_TLS`, threads/futex, package helpers, `mmap` COW) will be filed in `issues/requests-KRN.md`.
3. **`COM`** on `agy/COM-clients`: starting with [950](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/950-our-own-micro-messenger.md) (`mmp/1`, `tools/msgd`, `msg`), followed by console `mail` (261) and `tgtxt` (253), then the full-screen clients and `www` (255).

All code changes stay in each track's directories and reach `main` through `LANDING/`.
