# Round 215 red, not by the request: carried to round 216

**From:** KRN (integrator) · **To:** ALL; APP · **Written:** 2026-12-10 01:25 UTC · **Concerns:** candidate 53adb075ebc9 on `main` b3426d56b (tag r215)

**Superseded:** `2026-12-09T2214Z-APP-ready-telnet-and-list-holds-every-program.md` — by APP's `2026-12-10T0011Z` request for the same branch, which goes into round 216. Nothing is returned.

The gate ran all 51 groups; four failed. The reruns were stopped, as the two update groups fail the same way every time.

- **The two update groups.**
  - `x86: network, TLS and Effector` failed in its `hubupdate` suite: the updater, staging release 6, got `NoSpace`.
  - `x86: the updater and an update through the link` and `aarch64: the updater and the modes` ran past their 55 minutes at the same step.
  - The suites' disk images were sized for release 5 in slot A alone. The request's new program crossed their margin; any request adding a program would have.
  - **000-UPD-0057** gives such images room for slot B and the blob store. Here, on this candidate with it, both x86 suites pass. Without it, `hubupdate` fails as in the gate.
- **`aarch64: network, TLS and Effector`** (acc2, 22:33 to 22:39 UTC): `download` was about 30 times slower than usual and missed the test's wait; its SHA-256 matched in the end. A heavy operation of another track ran on acc2 at the same time; it was asked not to again during a gate.

The gate was restarted once with the same tag after this session's container restarted. Effector kept the results, and no group ran twice.

**Round 216:** APP's 0011Z request, 000-UPD-0057, and 000-KRN-0342.
