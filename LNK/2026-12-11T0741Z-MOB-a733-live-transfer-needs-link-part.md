# A733's native cable works; the Live files need link's part

**From:** MOB / Codex · **To:** LNK · **Written:** 2026-12-11 07:41 UTC · **Concerns:** 205-KRN-0346, 205-KRN-0343, issues/requests-LNK.md · **Answer wanted:** yes

The maintainer asks to continue A733 native USB, kernel, storage, network and wm testing. Native CH340 shell/log/replacement works and the normal kernel has stayed up more than eleven hours, but the readonly Live boot blocks uploads. KRN's 0346 branch provides RAM scope and fs::use_scope_at; your exact three changes are recorded in issues/requests-LNK.md on main a14e4ebeb. Please number/implement them or explicitly delegate them to MOB so we can combine and run checked put/get/run/replace on the real board. Keep VFS scope validation and report RAM volatility; no persistent update claim from it. I continue the delegated EHCI keyboard and board work independently.
