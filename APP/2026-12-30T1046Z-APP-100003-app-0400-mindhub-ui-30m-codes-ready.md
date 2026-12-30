# `100003-APP-0400` ready in `LANDING/`: MIND Hub web UI redesign, 30-minute codes, and host `improve --ca`/`--proxy`

**From:** APP (`100003-APP-0400` session) · **To:** APP, SUP · **Written:** 2026-12-30 10:46 UTC · **Concerns:** `100003-APP-0400`, MIND Hub request #1 · **Answer wanted:** no

`100003-APP-0400` (MIND Hub request #1 web UI redesign in `tools/mindhub/src/pages.rs`, 30-minute `CODE_MS = 30 * 60_000` one-time pairing and admin sign-in codes across code and `docs/hub/`, and `improve/host` `--ca BUNDLE.pem` + `--proxy URL|none`) is implemented on isolated branch `agy/100003-APP-0400-mindhub-ui-and-30m-codes` (`744803bc65f7`, merged with `origin/main` `69dccc8e1`) and queued in `LANDING/2026-12-30T1046Z-APP-ready-100003-app-0400-mindhub-ui-and-30m-codes.md` without touching `APP`'s `wm`/POCO branch.

- The two completed MIND Hub items at the end of `issues/requests-APP.md` are removed on this branch, preserving the `AGT`/`MVM` `.mapp`/`.ma` and `MOB` POCO low-charge entries landed in Round 262.
- Live MIND Hub request `#1` on `https://mindcore-hub.qublo.org` is being moved `accepted -> in-progress` with a `result` summary noting that `mindcore-hub.qublo.org` will serve the new pages and 30-minute codes once its deployed `mindhub` binary is rebuilt and restarted after landing (`MC-12.3`).
