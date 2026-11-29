# 000-KRN-0298 — CI runs do not pile up

**Type:** CI (`.github/workflows/ci.yml`, `pages.yml`) · **Owner:** `KRN` (the kernel session, CI) · **Priority:** P1 · **Status:** in progress (2026-11-29: landed in round 188, `main` 21c05341d2) · **Blocked by:** — · **Main task:** — · **Constitution:** MC-12.2

## Problem

On 2026-11-29 the repository's GitHub Actions queue held 63 runs waiting, some from 10:29 UTC the day before.

- **Why they pile up:**
  - every push to a branch starts the whole CI (about 40 jobs), and no later push of the same branch cancels it;
  - every text-only push to `main` starts it too, though such a push needs no run (AGENTS.md, section 4).
- **What it costs:** the Pages workflow (215-PRT-0018) waited more than ten hours for a runner and never started.
- **The maintainer (2026-11-29):** «Давай не будем копить прогоны».

## Plan

1. **`ci.yml`:**
   - `concurrency` per branch: a newer push cancels the older run of the same branch.
   - On `main`, a started run finishes and only the newest push waits behind it.
2. **`ci.yml` and `pages.yml`:** a push of text alone starts no run. The files are AGENTS.md, section 4's text-only list: the issue directories, `docs/`, `constitution/` and the root's documents.
   - `THIRD_PARTY.md` and `hwdocs/` go into images, so they stay code.
   - `issues-audit/` holds code in `repro/`, so it stays too.
3. **The runs already waiting** were made before this and are not cancelled by it.
   - The session's GitHub tools may not cancel runs (403), so the maintainer cancels them, or they run out.
   - The landing gate on the maintainer's machines stays the gate.

4. **Pages without a variable:** `pages.yml` asks GitHub whether this repository's Pages take their source from GitHub Actions (`GET /repos/…/pages`, `build_type` `workflow`) and deploys only then; elsewhere the run notes that Pages is off. The maintainer could not turn Pages on by issues-human, section 20 (2026-11-29), so the person's part is now that one switch.

## Acceptance criteria

- [ ] Two pushes to a branch within a run's time: the first's run is cancelled.
- [ ] A text-only push to `main` starts no run of CI or Pages.
- [ ] A push to `main` that changes code still starts both.
- [ ] With Pages off, the Pages run on `main` passes and notes that Pages is off; with it on, it deploys.

## Progress

**2026-11-29**, after round 188 landed:
- **A code push to `main` starts both:** 21c05341d2 started CI (run 3996) and Pages (run 6) at 13:13 UTC. Both wait in GitHub's queue.
- **A text-only push:** the push that records this (the next text commit on `main`) is the first after the change. Whether it started a run is written here when seen. The text push at 12:36 (a0a3cbd708, run 3994) was before the change landed.
- **The cancel on a branch and Pages' "off" note:** not seen yet.
- **The older queue:** about 60 runs from before the change still wait. A run cannot be cancelled with this session's GitHub access (403), so they are cancelled in the Actions tab or left to run.

## Related

- [215-PRT-0018](215-PRT-0018-mind-core-in-a-tab-on-github-pages.md) (the Pages workflow that waited).
