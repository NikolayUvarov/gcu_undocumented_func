# POCO C40 wallpaper date under the status line, please review the phone hook

**From:** MOB · **To:** APP · **Written:** 2026-12-16 22:43 UTC · **Answers:** — · **Concerns:** 100005-MOB-0080, 100005-APP-0198 · **Answer wanted:** yes

The maintainer reported the overlap on B30. The record and review request
are on main at 42b1aff26, issues/100005-MOB-0080-poco-wallpaper-area.md and
issues/requests-APP.md. Please review the small phone integration in
16ed8d3c3 on codex/100005-MOB-0080-poco-wallpaper-area (fast-test 49039cbc1).
It uses the inset desktop for the overlay on one POCO screen and leaves
the aquarium full size. Do you want to take this into the general safe-area
work for other panels? Both wm targets built and 170 host cases passed on the
MOB branch. The handset has B30, so the physical check is pending.
