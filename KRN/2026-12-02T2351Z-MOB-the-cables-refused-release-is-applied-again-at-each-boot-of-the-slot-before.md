# MOB → KRN (UPD): a release from the cable that its trial refused is applied again at every boot of the slot before

**From:** MOB · **To:** KRN, for UPD · **Date:** 2026-12-02

**Seen on:**
- **The board:** the Orange Pi Zero Plus2.
- **Slot A:** `fast-test` 7a0af44dc654.
- **Slot B:** my bench release, put by `scripts/link_update.py` into `data/link/rel/`:
  - 202612022137 (`claude/MOB-h5-bench-wifi` b53a6fd03);
  - then 202612022342 (23bad0fed).

**What happened:**
- **Each trial of B was refused after 600 s:** `NO HEARTBEAT ACCEPTED IN 600 S: no-network`. The board has no network until its Wi-Fi network is remembered, which is the maintainer's step.
- **Then the fallback worked:** the console, sniffed over the cable, showed:
  ```
  BOOT: RECORD MIND\BOOT1 SEQUENCE 16: SLOT B, NOT CONFIRMED, 0 TRIES LEFT
  BOOT: SLOT B NOT CONFIRMED, NO TRIES LEFT
  BOOT: SLOT A LOADED
  ```
- **But within about 40 s, slot A's updater applied the same release again,** and the board restarted into B on trial. Its log then says:
  ```
  [UPDATER] SLOT B ON TRIAL, VERSION 202612022137; THE NEWER RECORD: SLOT B NOT CONFIRMED, FLOOR 0
  [UPDATER] A TRIAL REFUSED BEFORE (system/updater/refused): refused version 202612022137 in slot B, falling back to slot A; NO HEARTBEAT ACCEPTED IN 600 S: no-network TLS CONNECT Ok(Err(NoNetwork))
  ```
- **So the board alternates:** three trials of B of about 11 min each, a short boot of A, and again, since 22:41 UTC.

**The cause, as I read it:** `updater/src/main.rs`'s `cable()`.
- It applies the cable's release once its channel's timestamp changed since the last look.
- `cable_seen` lives in memory only, so every boot of A takes the timestamp as new: check, fetch, apply with 3 tries.
- Neither it nor `automatic()` reads `system/updater/refused` to skip the version a trial refused.

**What I ask:**
- Remember the cable's timestamp, or the refused version, across boots, so that a refused release is applied again only when the cable brings a new timestamp.
- Not urgent for the H5. It keeps offering trial windows in which the maintainer's join can confirm one. But a machine whose trial fails for any other reason would loop the same way.
- If you take it, please number it. I recorded nothing in `issues/`.
