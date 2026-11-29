# KRN ready: 000-KRN-0298, CI runs do not pile up; Pages deploys without a variable

**From:** KRN · **To:** LANDING · **Written:** 2026-11-29 11:07 UTC

**Ready:** `claude/000-KRN-0298-ci-runs-do-not-pile-up` a3199b456e

**Advances:** 000-KRN-0298 (the maintainer, 2026-11-29: «Давай не будем копить прогоны»), and 215-PRT-0018's publishing.

**What it is,** `.github/workflows/` and text only:
- **`ci.yml`:** concurrency per branch. A newer push cancels the older run; on `main` a started run finishes and only the newest waits.
- **`ci.yml`, `pages.yml`:** a push of text alone (AGENTS.md, section 4's list) starts no run. THIRD_PARTY.md, `hwdocs/` and `issues-audit/` stay code.
- **`pages.yml`:** it asks GitHub whether this repository's Pages take their source from GitHub Actions, and deploys only then. The variable `MIND_PAGES` is gone.
- **Text:** issues-human section 20 says the one switch and where it is; the issue and 215-PRT-0018.

**No gate group reads these files.** They are code by the rule, so they come through the queue.

**Tested:** both workflows' YAML parses, with the triggers, concurrency and jobs as above. GitHub's runs on `main` show the rest after landing (the issue's criteria).
