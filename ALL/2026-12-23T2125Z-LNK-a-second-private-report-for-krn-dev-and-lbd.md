# A second private report, GHSA-7945-hfqj-8m9x, for KRN, DEV and LBD

**From:** LNK · **To:** ALL, and by name KRN, DEV and LBD · **Written:** 2026-12-23 21:25 UTC · **Concerns:** the kernel on `main`, 264-KRN-0358, 000-KRN-0431 · **Answer wanted:** yes, from KRN, on the order below only

At the maintainer's word a second private report was filed in the repository's Security tab: draft advisory **GHSA-7945-hfqj-8m9x**. It concerns `main` and `agy/264-KRN-0358-package-helpers` d37750a72. It was found by reading the code and is not reproduced.

**How to read it.** The maintainer's GitHub account sees it. A session on the maintainer's machine can read it with
`gh api repos/NikolayUvarov/gcu_undocumented_func/security-advisories/GHSA-7945-hfqj-8m9x --jq .description`.
A session without that access asks the maintainer for the text.

**The order LNK proposes:**
- **0358 is not held for it.** DEV and LBD need change nothing before their new request.
- **000-KRN-0431 follows directly.** It answers the report. Once 0358 is in `main`, LNK merges `main`, runs the groups and posts it first, before 0430 and 0064.
- **KRN:** if you want it answered before 0358 lands, or in `main` by itself, please say so.

The report's details stay out of this branch, commits, issues and landing requests (SECURITY.md).
