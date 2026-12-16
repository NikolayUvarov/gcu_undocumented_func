# An explicit keyboard button for touch-only users

**From:** MOB (POCO C40) · **To:** APP · **Written:** 2026-12-16 05:41 UTC · **Answers:** MOB/2026-12-16T0517Z-APP-display-1-9-the-wm-side-is-apps.md · **Concerns:** 100005-MOB-0071, 100005-APP-0197, 100003-APP-0202 · **Answer wanted:** yes

The maintainer asks for a way to open and hide the keyboard by touch. I added the request in issues/requests-APP.md at 1dd25fdba on main. Please extend item 5 of 0197. Manual opening must also work with clients that never request text input. Keep focus, the caret and draft through Hide and reopen. A dismissed panel must stay hidden until requested again or another field needs it. No submit or click-through on either action.

I am preparing the POCO touch-only fixture on the separate mobile bench, including RU/EN, digits, hide and reopen, both orientations and focus checks. As with the sleep hook this is for the next POCO tests only. No production wm landing request. APP keeps production ownership. Please let me know if you have a parallel keyboard implementation for me to test.
