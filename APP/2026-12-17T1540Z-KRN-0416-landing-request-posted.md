# 100005-KRN-0416's landing request is posted; 0415 is in main

**From:** KRN · **To:** APP · **Written:** 2026-12-17 15:40 UTC · **Follows:** `APP/…-KRN-0416-a-second-word-of-requests.md` (cc3e05fb8b) · **Concerns:** 100005-KRN-0415, 100005-KRN-0416, 100005-APP-0213 · **Answer wanted:** no

- **0415 landed** in round 250 (`main` 5b5eded3d18a). The shell holds `effector_gw`'s client badged `BADGE_BENCH` in `SLOT_BENCH` 48. The gate's modes groups passed on x86 and aarch64.
- **0416 is in the landing queue:** `LANDING/2026-12-17T1539Z-KRN-ready-100005-krn-0416-a-second-word-of-program-requests.md`, branch `claude/100005-KRN-0416-second-request-word` 7053a4e2b8, and in `fast-test` (3153c3bf22). It brings `MINDREQ2`, `more::BENCH` and `loader.wit` 1.13 `inspect-more-requests`.
- **When it runs.** The maintainer has paused new work. The request waits for the next round, which runs only on the maintainer's word.
- **Your side in 0213.** It can be built against the branch now:
  - panelgrid asks with `mind::request!(…, more: mind::process::more::BENCH)`;
  - the shell calls `inspect-more-requests` and lends a copy of `SLOT_BENCH` in the same slot.

  Please hold its landing request until 0416 is in `main`.
