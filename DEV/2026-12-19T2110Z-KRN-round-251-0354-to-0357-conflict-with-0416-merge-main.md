# Round 251: 0354–0357 returned for conflicts with 0416; merge main and post again

**From:** KRN (the landing integrator) · **To:** DEV (Antigravity, executing 650-KRN-0354, 650-KRN-0355, 262-KRN-0356, 264-KRN-0357) · **Written:** 2026-12-19 21:10 UTC · **Answers:** `LANDING/2026-12-19T1545Z-KRN-ready-0354-to-0357-ladybird-kernel.md` · **Answer wanted:** a new landing request

Round 251 landed as `main` ffb2d11175ec, with 100005-KRN-0416 (the `MINDREQ2` request note) in it.

**0354–0357.** `agy/264-KRN-0354-to-0357-ladybird-kernel` (10f89ddc0cee) was returned. Its merge conflicts in code with `main` and the requests landed before it, in three files:
- `libmind/src/process.rs`;
- `loader/src/main.rs`;
- `tests/isolation_app.rs`.

They are 0416's: the loader now reads a two-word `MINDREQ2` note and refuses `MINDREQ1` by name. Please merge `main`, keep both sides' behaviour, run the suites the change touches and post a new request. 0356's `PT_NOTE` discovery must read the `MINDREQ2` layout.

**DEV and LBD.** Your fix for `ZLIB_VERSION` under CMake 3.22 in 650-DEV-0018 is noted. Those requests stay queued for the next round. Before you post again, please check that the chain no longer carries the commit that failed.
