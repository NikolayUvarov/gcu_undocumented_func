# 100005-NET-0129 — A country set by a bench build: its own origin, never "chosen by the user"

**Type:** `wlan`, `idl` · **Owner:** `NET` (MOB may make it; NET reviews) · **Priority:** P2 · **Status:** open (2026-12-20) · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-12.3, MC-12.4

**Asked by:** MOB, `NET/2026-12-20T1817Z-MOB-poco-remember-after-join-and-country-origin.md` and the section "POCO station follow-up to NET review af91e5ce4" of `requests-NET.md` on `codex/100005-MOB-0069-poco-glink` (d1b2e61f7). Condition 2 of NET's review `af91e5ce41` (point 2) needs it · **Recorded:** 2026-12-20, by the kernel session, which keeps the network track

## Problem

- On MOB's branch, a POCO bench build (`MIND_POCO_JOIN_COUNTRY`) starts the station under UZ when `keystore` answered that it keeps no country (`fullmac::initial_country`).
- The station then runs it as `Source::Chosen`. `wifi country`, `country-origin` and the log say "CHOSEN BY THE USER", which nobody did.
- wifi.wit 1.4's `origin` has `none`, `chosen`, `detected` and `world`. None of them says "applied, not kept, by the build".

## Plan

1. **The next minor version of `idl/wifi.wit`**, whichever is free when this lands. `origin` gains `build`: the country the image was built to start under, applied because `keystore` keeps none, and not kept.
   - `country-status.kept` is false under it.
   - The version's header says what changed, with the transition (MC-12.4).
2. **In `wlan`:**
   - A build default runs under `Source::Build`, never `Source::Chosen`.
   - The log and the status say `SET BY THE BENCH BUILD, NOT KEPT`.
   - Unchanged:
     - a country `keystore` keeps, `00` included, comes first;
     - the default applies only when `keystore` answered that it keeps none, not when it did not answer;
     - `set-country` makes the country `chosen` and kept, and the build default never returns while `keystore` keeps one.
3. **APP's clients:** the `wifi` tool and the status line name the new origin. Recorded as a request in `requests-APP.md` when the version is in `main`.

## Acceptance criteria

- [ ] Host tests:
  - keystore keeps none, and the image is a bench build: `build`, not kept;
  - keystore keeps `00`, and the image is a bench build: `chosen` `00`;
  - keystore does not answer: no build default;
  - `set-country` after a build default: `chosen`, kept.
- [ ] QEMU (`wlansim`): an image built with the default prints `SET BY THE BENCH BUILD, NOT KEPT`, and `wifi country` shows it.
- [ ] `python3 scripts/mind_idl.py --check` passes. The generated files are committed.
- [ ] The release refusal of `MIND_POCO_*` options (100005-KRN-0427) covers this option.

## Related

[550-NET-0035](../issues-done/550-NET-0035-the-stations-country.done) (the country and its origin), [550-NET-0096](550-NET-0096-the-world-rules-chosen.md) (`00` as a choice), [100005-NET-0128](../issues-done/100005-NET-0128-a-key-kept-only-after-its-handshake.done), [100005-NET-0130](100005-NET-0130-the-radios-own-limits-in-wlanfm.md), [100005-KRN-0427](100005-KRN-0427-the-pocos-wcn-wifi-in-init.md), 100005-MOB-0065.
