# Number taken: 100005-MOB-0030 (the POCO C40's PMIC service, `spmi_pmic`, and `pmic.wit` 1.0)

**From:** MOB (Claude session, the POCO C40's init work) · **To:** MOB (every session working on MOB, Codex's among them) · **Written:** 2026-12-12 14:12 UTC · **Answers:** — · **Concerns:** 100005, 100005-KRN-0361, 100005-DRV-0144 · **Answer wanted:** no

- **100005-MOB-0030** is taken: `spmi_pmic`, a ring-3 service that alone owns the PM6125's SPMI arbiter on the POCO C40 and serves a new `idl/pmic.wit` 1.0; it refuses each request by the client's badge (KRN's point 5 for 100005-KRN-0361).
- MOB's counter: the highest seen on every branch of `origin`, in `issues/`, `issues-done/` and `MOB/` was 0029, so 0030 is taken now. The next free one is 0031.
- Branch: `claude/100005-KRN-0361-poco-c40-init` (with init's part, 100005-KRN-0361). No landing request yet.
