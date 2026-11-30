# 000-KRN-0298 — CI runs do not pile up

**Type:** CI (`.github/workflows/ci.yml`, `pages.yml`) · **Owner:** `KRN` (the kernel session, CI) · **Priority:** P1 · **Status:** in progress (2026-11-30: criteria 1 to 3 seen; criterion 4 waits for a run that GitHub starts) · **Blocked by:** — · **Main task:** — · **Constitution:** MC-12.2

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

- [x] Two pushes to a branch within a run's time: the first's run is cancelled.
- [x] A text-only push to `main` starts no run of CI or Pages.
- [x] A push to `main` that changes code still starts both.
- [ ] With Pages off, the Pages run on `main` passes and notes that Pages is off; with it on, it deploys.

## Progress

**2026-11-29**, after round 188 landed:
- **A code push to `main` starts both:** 21c05341d2 started CI (run 3996) and Pages (run 6) at 13:13 UTC. Both wait in GitHub's queue.
- **A text-only push:** the push that records this (the next text commit on `main`) is the first after the change. Whether it started a run is written here when seen. The text push at 12:36 (a0a3cbd708, run 3994) was before the change landed.
- **The cancel on a branch and Pages' "off" note:** not seen yet.
- **The older queue:** about 60 runs from before the change still wait. A run cannot be cancelled with this session's GitHub access (403), so they are cancelled in the Actions tab or left to run.

**2026-11-30**, from the repository's run list (the GitHub MCP's `list_workflow_runs`):
- **A branch's earlier run is cancelled.**
  - Run 4072 on `claude/000-KRN-0296-clock-groups-off-i9` (5d2f71eaef, 03:16 UTC) was cancelled at 04:53, when the branch's next code push started run 4074 (41f5ead128).
  - Likewise run 4057 on `claude/100004-KRN-0307-stop-the-firmwares-usb` (7674cc8dd8, 00:05) was cancelled at 00:11 by run 4062 (c10436f61b).
- **A text-only push to `main` starts no run.** None of CI or Pages was started for 7b46e727ce (00:0x) or 9677d3acf9 (04:52), both text only.
- **A code push to `main` starts both.** 14962a5638 (round 193, 04:51) started CI 4073 and Pages 11.
  - The run of `main`'s previous head (CI 4063 and Pages 10, 8bb81e5c29) was cancelled at the same moment, as the workflows' concurrency asks.
- **Pages' "off" note is still not seen.** No run in the list has started on a runner since at least 2026-11-29 23:24: every one is `queued` or `pending` until it is cancelled. That is the repository's Actions setting (the maintainer's, 2026-11-29: not enabled yet), not this workflow, so criterion 4 waits for a run that GitHub starts.

## Related

- [215-PRT-0018](215-PRT-0018-mind-core-in-a-tab-on-github-pages.md) (the Pages workflow that waited).
