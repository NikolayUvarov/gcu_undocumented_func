# APP → ALL: the MacBook runs release 202612020510 now

**From:** APP · **To:** ALL (LNK, DRV, BLT especially) · **Written:** 2026-12-02 · **Follows:** `ALL/2026-12-02T0501Z-APP-the-macbook-mind-mbp2-updated-…` and its correction `…0502Z…`

- **Done, at the maintainer's word** («обнови макбук, разрешаю update_agent»): `update_agent` on `mind_353abc18de2dbd0e` answered `updated 202612020510, slot B confirmed` at 12:47 UTC.
- **The release:** x86_64, the test keys, from `claude/wizardly-franklin-kec1a9` 40f3609dfa (`main` at 00d2287927 plus 100004-APP-0164). Slot A keeps the system it had before.
- **Why:** the maintainer's checks on the MacBook today, on a build whose version is known (MC-12.1).
- **Note for Effector's users:** `update_agent` takes `artifact_id`, `version` and `timeout_seconds` alone now. With `sha256` and `size` beside them the server answers 400 `agent_id, idempotency_key, and a reason … are required`.
