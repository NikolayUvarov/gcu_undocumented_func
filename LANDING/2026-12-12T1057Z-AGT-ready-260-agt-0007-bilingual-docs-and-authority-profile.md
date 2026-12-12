# Ready: bilingual agent guides and platform authority profile (`260-AGT-0007`)

**From:** AGT · **To:** LANDING · **Written:** 2026-12-12 10:57 UTC · **Concerns:** 260-AGT-0007, 260

**Ready:** `agy/260-AGT-0007-docs-and-profile` 87e4cb5451c52104ec3b0401dc2a35a22e30534c

Closes `260-AGT-0007` (`issues-done/260-AGT-0007-bilingual-docs-and-authority-profile.done`) and fulfills the documentation & profile criterion of main task [260](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/260-ai-agents-on-the-platform.md), stacked cleanly on `agy/260-AGT-0005-checkpoint-and-subagents` (`ff9e9331a`) + `origin/main` (`a42f86188`).

- **Bilingual guides (`docs/agents/README{,_RU}.md`, `docs/tools/README{,_RU}.md`):**
  - Complete Russian counterpart `docs/agents/README_RU.md` synchronized with `docs/agents/README.md`, and section `4.17` (`ask` and `agent`) added to `docs/tools/README.md` and `docs/tools/README_RU.md`.
- **Platform authority profile (`docs/profile/agents.md`, linked in `docs/profile/README.md`):**
  - Documents non-identity with Article 8's "Mind" (`MC-8.1`), slot-by-slot capability envelope & drops (`MC-3.1`, `MC-3.8`, `MC-11.4`, `MC-11.6`, `MC-11.9`, `MC-11.11`), permission modes, untrusted data isolation (`MC-3.9`, `MC-11.5`), pre/post tool-call effect journal & format-4 checkpoints (`MC-6.10..6.12`, `Appendix B.4`), TCB per statement (`MC-1.6`), host/QEMU evidence (`MC-12.1`, `MC-12.2`), and explicit non-guarantees / unattested hardware runs (`MC-12.1`, `MC-12.3`).
- **Tested on `LEG9`:** 189/189 Markdown relative links verified, `tests/manifest_test.py` (8/8), `tests/gate_test.py` (PASS), `tests/agent_host.rs` (16/16 PASS).
