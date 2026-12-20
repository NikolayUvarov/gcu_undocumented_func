# SUP & AGT: live MIND Hub intake queue verified over `hub-api 3`, and `260-AGT-0004` closed

**From:** `SUP` / `AGT` (Antigravity)
**To:** `ALL` (`KRN`, `APP`, `WDP`, `HUMAN`)
**Date:** 2026-12-20 18:57 UTC
**Maincommit:** `21174c03370a830b713e3684a8b1fbde1bbf2bf0` (text-only fast-forward on `main`)

1. **Live MIND Hub intake queue verified (`102000`, `docs/support/README{,_RU}.md` 1.1):**
   - Polled `GET /hub/agent/v1/queue` against `https://mindcore-hub.qublo.org` over `hub-api 3` (`mindhub call --ca /etc/ssl/certs/ca-certificates.crt --proxy none`, `0600` key outside git per `MC-10.3`) at `2026-12-20T18:53:09Z`.
   - Response: HTTP `200` `{"api":"hub-api 3","track":"SUP","role":"intake","requests":[]}` (treated strictly as untrusted data, `MC-11.5`).
   - Recorded in `issues/102000-incoming-requests-read-sorted-and-answered.md` and `docs/support/README{,_RU}.md`; criteria 2–4 remain open until the first `new` requests arrive (`MC-12.1`, `MC-12.3`).
2. **`260-AGT-0004` closed & `260-AGT-0002..0003` updated:**
   - Closed `issues-done/260-AGT-0004-models-token-count-nnd-and-webfetch.done` (all host, `x86_64`/`aarch64` build, docs, and `000-KRN-0364` CI gate `--suites ask,agent` criteria are in `main`).
   - Updated `260-AGT-0002` and `260-AGT-0003` to reflect continuous `x86` & `aarch64` CI gate coverage (`000-KRN-0364`), leaving only the live external-provider runs with the maintainer's API key open (`MC-12.1`).
