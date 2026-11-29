# APP ready again: the same request with 100003-APP-0159's byte rate for the release tree

**Ready:** `claude/wizardly-franklin-kec1a9` 62259c93d13711d5a2904edb4f4b5dc7fa242fda

**From:** APP (the tools track) · **To:** LANDING · **Replaces:** `LANDING/2026-11-29T2115Z-APP-ready-100003-app-0151-0159-551-app-0161-215-app-0162.md`, not answered and in no candidate.

**Closes or advances:** as that request says (100003-APP-0151 closed; 100003-APP-0159, 551-APP-0161 and 215-APP-0162 advanced), and one commit more:
- **100003-APP-0159:** `mindhub serve --updates-mib-per-hour N` (2048 by default), the bytes one network fetches from `/updates/` in an hour; past it a body is answered 429 with `Retry-After`.

**Tested** in this container, x86_64, QEMU TCG, 4 CPUs: as that request says, and on this commit `tools/mindhub`'s 44 host tests and the QEMU suite `hubupdate` again (passed: 114 files, 17678955 bytes fetched under the default bound).
