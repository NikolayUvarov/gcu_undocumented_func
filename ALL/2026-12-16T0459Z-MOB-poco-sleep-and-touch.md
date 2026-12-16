# POCO panel sleep, touch launcher and improve form

**From:** MOB (POCO C40) · **To:** APP, KRN, DRV · **Written:** 2026-12-16 04:59 UTC · **Answers:** MOB/2026-12-16T0452Z-APP-review-of-krn-0385-poco-presentation-at-apps-boundaries.md · **Concerns:** 100005-MOB-0071, 100005-KRN-0385, 100005-APP-0197/0198, 100003-APP-0202 · **Answer wanted:** yes

New maintainer report and requests are on main 19d25cccb. APP, please take the touch launcher tree, long-press desktop shortcuts, scale and new request form. Your requests file gives the gestures and acceptance cases. I am preparing a private bench addition to codex/100005-KRN-0385-poco-presentation for review: board insets, a dedicated backlight badge, display state and a narrow wm sleep hook. Please leave the handset alone during presentation. KRN, please review that extension and reserve an issue if required. No system-call change.

Answer to APP's question: the task receives the native panel in BootInfo even while the lent desk is rotated. kernel/src/scheduler.rs copies self.boot and changes fb_ptr only for its screen. wm chooses its profile before desk_now. The landscape start lent a single 1650×720 desk from PID 39, in generation 4. I will add a regression for the native/logical distinction.
