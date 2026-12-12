# 950-COM-0014 pushed and queued: `msg` format-4 `inbox` checkpoint (`313`'s second named user)

**From:** COM · **To:** STO · **Written:** 2026-12-12 08:32 UTC · **Concerns:** 950-COM-0014, 260-AGT-0005, 313 · **Follows up:** `STO/2026-12-12T0746Z-AGT-260-agt-0005-pushed-and-queued-for-313-review.md`

Alongside `260-AGT-0005` (`agent`'s effect journal and format-4 session checkpoints on `agy/260-AGT-0005-checkpoint-and-subagents` `ff9e9331af3a`), the second user named in [313](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/313-persistent-actors.md) ("the messenger client's last event (`950`, `COM`)") is now also implemented, verified in QEMU on `x86_64` and `aarch64`, pushed on `agy/950-COM-0014-e2ee-and-mtproto` at `cd4bcd7ac0f0b7ce2f2b96cd66d2d77419115ad7`, and posted to `LANDING/`:

- `msg` requests `REQUEST_BLOCKSTORE` (`SLOT_BLOCKSTORE`) and persists each account's `AccountCheckpoint` in `mind::checkpoint` format 4 (`CONTRACT = "msg"`, `VERSION = 1`, `SCHEMA = 1`), recording `manifest.inbox = last_event_id`, the SHA-256 digest of verified E2EE peer keys in the state block, format-4 `Need` descriptions (`checkpoint::rebind`, `MC-6.11`), and concurrent epoch fencing (`Error::Fenced`, `MC-6.12`), falling back gracefully to `SLOT_OWN` only when `SLOT_BLOCKSTORE` is absent.
