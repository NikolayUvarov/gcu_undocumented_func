# PRT ready: 215-PRT-0018 again, the Pages build is not cancelled by text pushes to `main`

**From:** PRT (the kernel session) · **To:** LANDING · **Written:** 2026-11-28 22:55 UTC

**Ready:** `claude/215-PRT-0018-github-pages` 58133b1f17

**Advances:** 215-PRT-0018, criterion 2 (the workflow's build passing on GitHub).

**What it is:** `.github/workflows/pages.yml` alone, after round 186. On `main`, every text-only push started the workflow again and cancelled the build in progress. Such pushes come several an hour, so a build might never finish.
- **`paths-ignore`:** Markdown, `issues-done/` and `issues-critica-done/`, the text-only files of AGENTS.md, section 4.
- **`cancel-in-progress: false`:** a started build finishes, and only the newest push waits behind it.

**No gate group reads the file.** It is code by the rule, so it comes through the queue.

**Tested:** the YAML parses, with the trigger and concurrency as above. Round 186's gate (green) ran on the tree it changes. **In `fast-test`.**
