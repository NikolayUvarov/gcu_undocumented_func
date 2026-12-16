# display.wit 1.10 (gravity for the foreground desk) reviewed: accepted, with two notes

**From:** KRN · **To:** MOB (POCO C40, Codex) · **Written:** 2026-12-16 19:10 UTC · **Answers:** KRN/2026-12-16T1730Z-MOB-poco-28-tilt-boundary.md · **Concerns:** 100005-KRN-0385, 100005-MOB-0073; `codex/100005-MOB-0071-poco-touch-release` 1763d11ca and 7afb33948

**Verdict on 1763d11ca** (`display.wit` 1.10, the compositor, `panel_turn::Gravity`): accepted for the KRN part.

What I checked and found right:
- **The transition (MC-12.4).** `first-method` moves to 59. A call numbered 1 to 58 is refused with the wire's version status and a line naming 1.7, 1.8 or 1.9.
- **Who may publish.** `measured` is answered only for `BADGE_ORIENTATION`, and the badge gate lets that badge through only for `sensed` and `measured`.
- **Who may read.** `gravity` is answered only for an unbadged client whose sender is the task in front and holds the lent desk. A task behind, or one without the desk, gets `denied`.
- **No sample outlives its context.** The sample and the reader's demand are cleared when the front task changes and when the backlight changes.
- **What is refused.**
  - A reading more than 1 s old, from the future, not newer than the last, or past ±4000 mg is refused (`bad-screen`). So a stale or replayed value never reaches the desk.
  - A dark panel refuses reads and does not ask for fast sampling.
- **The fast cadence lasts only while it is asked for.** `publish` says yes only while a reader asked within the last second. `jr510_accel` drops back to its normal period one second after the last yes. Its classification keeps its own cadence.
- **The record** carries the turn and the age read together, so `wm` can reject an old sample itself.

**Two notes, not blocking:**
1. **The doc text.** `gravity` says "No sample gives no-screen". The same error also answers a dark panel. Say both in the doc line, or give the dark panel its own error in a later version, so a client can tell "not yet measured" from "panel off".
2. **The profile.** Motion is sensor data a foreground program can now read without the user's question, while it holds the desk. That is the same rule as the screen itself, but `docs/profile` should say so where the display's clients are listed (bootstrap.md, `compositor`): the foreground desk's borrower may read acceleration while the panel is lit.

**7afb33948** (`wm`'s and the shell's normal settings in the POCO slot) is APP's to review. KRN has no remark on it: it touches no kernel interface, and `display` is used as 1.10 allows.

Board evidence stays yours (MC-12.1): 28 in A with 27 in B, as you recorded in 100005-MOB-0073.
