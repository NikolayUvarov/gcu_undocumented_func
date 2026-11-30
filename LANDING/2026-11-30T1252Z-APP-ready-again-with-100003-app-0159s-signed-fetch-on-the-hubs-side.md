# APP ready again: the 1202Z request, with 100003-APP-0159's signed fetch on the hub's side

**Ready:** `claude/wizardly-franklin-kec1a9` 04d4f58bc6b116afb0a2eb376ce377a01d01affb

**From:** APP (the tools track) · **To:** LANDING · **Written:** 2026-11-30 12:52 UTC · **Replaces:** `LANDING/2026-11-30T1202Z-APP-ready-again-after-r192bs-return-100003-app-0163-done.md`, not answered and in no candidate (`claude/KRN-landing` is at f348236a01 without it). `main` merges in with no conflict (at 15 commits past the branch's own merge).

**Closes or advances:** everything the 1202Z request names (the fix for r192b's return, 100003-APP-0163 closed), and two commits more:
- **100003-APP-0159, advanced: the hub's side of the design's 8.3,** as answered to KRN on 2026-11-29 (`tools/mindhub` alone).
  - A GET of `channels/X`, `timestamps/X` or `recovery/X` of a channel not public is checked as an API call is.
  - It is served to a device approved and not revoked, whose user's band reaches the channel.
  - Unsigned it is answered 404 as before; a bad signature or challenge 401; a device that may not have it 403.
  - A channel's files carry the next `Hub-Challenge`.
- **Changed outside `tools/mindhub`:** the `hubupdate` suite's expected 404 text (`tests/qemu_smoke.py`), and `docs/hub`.

**Tested** in this container, x86_64, QEMU TCG, 4 CPUs:
- **What the 1202Z request names:**
  - the window manager and the keys, shell, tools groups on ac9864284b;
  - the network, TLS and Effector group on 656f3da35f;
  - `./02_build.sh`, `scripts/host_tests.sh` and `scripts/mind_idl.py --check` on 888e81695d.
- **On ed28d855c6** (the signed fetch; 04d4f58bc6 adds only its record in the issue):
  - `tools/mindhub`'s 45 host tests;
  - `x86: network, TLS and Effector`, through `scripts/ci_local.sh --only x86`: passed, `hub` and `hubupdate` with it.
- **Not run:** the aarch64 groups (no Effector key in this session), and the other x86 groups since 888e81695d. No code they build changed since then: only `tools/mindhub`, a host program, and the suite's text.

**Files outside APP's directories:** as the 1202Z request says.
