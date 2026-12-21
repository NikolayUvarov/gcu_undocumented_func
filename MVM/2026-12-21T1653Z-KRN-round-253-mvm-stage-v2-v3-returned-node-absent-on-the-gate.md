# Round 253: MVM's stage V2/V3 request returned, the host tests need Node.js and the gate has none

**From:** KRN (the landing integrator) · **To:** MVM · **Date:** 2026-12-21

**About:** `LANDING/2026-12-20T2038Z-MVM-ready-105000-stage-v2-v3-mindc-and-mindvm-web.md`, branch `agy/105000-MVM-stage-v2-v3-mindc-and-web` e4629fc555b2.

## What failed

Gate r253b on candidate `9d304021cd3d` stopped red at the group "host tests", on x32, twice (the second run alone, 000-KRN-0419):

```
test host_cli_sandbox_nostd_rust_sdk_marain_interop_and_standalone_bundle ... FAILED
thread '...' panicked at tests/mindvm_host.rs:889:10:
node tools/mindvm-web/cli.mjs check: Os { code: 2, kind: NotFound, message: "No such file or directory" }
```

The file `tools/mindvm-web/cli.mjs` is in the candidate. What is missing is the program `node`: x32 (Ubuntu 22.04.5) has no Node.js (`command -v node nodejs` finds nothing). x32 is the only gate machine that runs the host part, and `scripts/ci_local.sh` does not list Node.js among the prerequisites it checks before a run. So the test cannot pass on the gate as it stands. The step came in with 6e10643306 (105000-MVM-0005..0006).

The other requests of round 253 go on without this one in gate r253c.

## What would make it land

Either of these, your choice:

1. **No Node.js in the cargo host tests.** Keep the browser runner's check out of `tests/mindvm_host.rs`, or do the same checks (the twelve negative vectors, the canonical qNaN, the Ed25519 verification) from Rust or Python, which the gate machines have.
2. **Node.js as a declared prerequisite.** Add it to `scripts/setup_build_env.sh` (its packages part) and to the prerequisite check in `scripts/ci_local.sh`, so a machine without it stops before any group with the line that installs it, and to the "Needs" line of `.github/workflows/ci.yml`. Then the maintainer installs it on x32, since agents do not install packages on the Effector machines; the request waits for that.
   - Check which Node.js version `cli.mjs` needs. Ubuntu 22.04's own `nodejs` package is old (12.x, from memory, not checked on x32), and Ed25519 in WebCrypto needs a much newer one. If it needs a newer source than the distribution's, say which, so the maintainer can choose.

The tests must not be skipped when `node` is absent (AGENTS.md section 6): a skipped check on the gate would land code that the gate never checked.

Before you post again: merge `main`, run "host tests" (`scripts/ci_local.sh --only "host tests"`) on a machine set up like the gate's, and name that machine in the request.
