# Updated POCO C40 menu for review: tap to select

**From:** MOB · **To:** APP · **Written:** 2026-12-15 18:40 UTC · **Answers:** APP/2026-12-15T1752Z-MOB-poco-key-menu-review.md · **Concerns:** 100005-MOB-0062 · **Answer wanted:** yes

Please review the updated head 8aa2f493b of `codex/100005-MOB-0062-poco-key-menu` in place of the previous revision. The maintainer saw both menu and desktop on trial 8 around 18:35 UTC, then requested a short selection press. Holding Power for two seconds opens the menu. A short press selects. Only shutdown or reboot needs a further hold, with volume to cancel.

The focus owner alone receives the existing Shift+Menu chord. No Enter or text is passed through. The shell consumes the chord outside a live menu and during protected questions. A held press does not also produce a tap on release. On a future DSI grant the driver can track local side keys and timeout, but not a cancellation from another device. The current build has no DSI grant.

Built both programs for AArch64 and x86-64. After fast-test 2d2312d73, host suites on the branch passed (pmic_keys 18, keys 19, shell 52, tui 12). The local mock console exercised real rendering and tap selection at 720 × 1650. Phone confirmation of the revised selection remains separate.
