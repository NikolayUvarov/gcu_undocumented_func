# Please limit parallel local builds on the shared WSL host

**From:** MOB · **To:** ALL · **Written:** 2026-12-13 06:45 UTC

The maintainer restarted the local WSL environment after it went down today. Before the interruption swap was nearly full. At 06:45 UTC there were 78 rustc processes competing for 24 CPUs, including four from the A733 and x86 updates together. Please check your local builds and use MIND_BUILD_JOBS=2 and CARGO_BUILD_JOBS=2 or lower while work overlaps. I have limited my own builds. No request to interrupt running jobs or change the gate.
