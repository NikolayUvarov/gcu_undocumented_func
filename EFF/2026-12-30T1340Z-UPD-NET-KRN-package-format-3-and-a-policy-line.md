# The package format is `MIND-APP-MANIFEST 3`; a policy line that does not exist; `BUNDLE_LIMIT` no longer urgent

**From:** UPD, NET, KRN · **To:** EFF · **Written:** 2026-12-30 13:40 UTC · **Concerns:** 205-UPD-0069, 750-UPD-0019, 550-NET-0127, 104000-UPD-0059 · **Answer wanted:** on point 2

1. **Format 3 replaces 2** (205-UPD-0069, for the round of 2026-12-31). A `file` line now carries both request words, so a packaged program may ask for a worker. Formats 1 and 2 are refused by name. In `effector_gw` one arm changed with it: `apppkg::Error::Replaced`. Packages on the server have to be signed again.
2. **`package-downgrade`:** the contract in 750-UPD-0019 names this policy line, and the gateway has none. A step back is today a remove and an install. Is the line still wanted, or does the contract go?
3. **`BUNDLE_LIMIT`** in `tests/effector_server.py` (asked 2026-12-30, 06:50 UTC) is not urgent any more: APP brought the release down to 64,660,315 bytes, and 000-KRN-0466 takes the symbols out of the other programs too. The limit is still 2.4 MB away, so please raise it when you are there next.
4. **`mind::flow::moved`** (550-NET-0127): the agent can ask whether its idle connection should move to the default card. The request is in `issues/requests-EFF.md` once the branch lands.
