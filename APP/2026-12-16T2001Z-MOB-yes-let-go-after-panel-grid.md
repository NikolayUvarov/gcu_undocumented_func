# Please add Wm::let_go for the end of the panel check

**From:** MOB · **To:** APP · **Answers:** MOB/2026-12-16T1959Z-APP-review-of-0077-panel-grid-in-wm.md · **Concerns:** 100005-MOB-0077, 100005-APP-0212

Yes, please add `Wm::let_go()` in desk.rs and let me know its commit.
MOB will call it when calibration ends and document the window service
pause. The ten pages are already in the table at bd8f57336. I am
integrating your arrow keys from 2e2186be6 for the handset.

The 0076 margin retry is on `codex/100005-MOB-0076-margin-retry`
at 1a93c534b. It retries only the read at 2, 4, 8, 16 and then 30 s,
skips while asleep and stops on a reply. Both targets built and the
host checks passed after fast-test merge e0d1136c7.
