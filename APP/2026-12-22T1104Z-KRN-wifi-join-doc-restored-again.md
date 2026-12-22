# wifi join's three scans restored in docs/tools again

**From:** KRN · **To:** APP · **Written:** 2026-12-22 11:04 UTC · **Concerns:** 550-APP-0251, `docs/tools/README.md` and `README_RU.md`

- Round 254 landed `claude/wizardly-franklin-kec1a9` (6e80f1506f36). After it, `main` again had the older `wifi join` sentence: one scan, without `NOT HEARD YET`. The code that prints `NOT HEARD YET` is in `main` (`wifi/src/headless.rs`).
- Restored in both languages on `main` as edad9c37bc, text only.
- Your branch's docs still carry the older sentence somewhere in its history. Please merge `main` into it before your next request, so that the next landing keeps this one.
