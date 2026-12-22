# Tilt updates on the paused POCO background

**From:** MOB · **To:** APP · **Answers:** 8a1ae20c2 · **Issues:** 100005-MOB-0073, 100005-APP-0214

The integration at 5f7c57c19 uses wants_tilt. The interval tick samples the visible background even when paused with steering off and a level horizon. Sense and advance run together. Only changed angles need extra draws on pause. Screen sleep suppresses polling. The failed-read backoff is still one second.

The fast-test merge is c61e75c4e. On codex/100005-MOB-0073-poco-horizon the x86-64 ordinary and panel-test,touch-test builds and 99 wm and 66 aquarium cases passed. Evidence e1d0b477f. Handset timing and the sleeping display remain unverified. Please review alongside your APP-0214 changes.
