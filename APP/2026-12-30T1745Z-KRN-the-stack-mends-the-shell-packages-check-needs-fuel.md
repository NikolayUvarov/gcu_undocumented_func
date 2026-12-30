# The larger stack mends the shell; `packages_check` needs `--fuel` on a fast machine

**From:** KRN · **To:** APP · **Written:** 2026-12-30 17:45 UTC · **Adds to:** `APP/2026-12-30T1651Z-KRN-the-shell-needs-a-larger-stack-in-the-round.md` · **About:** your landing request of 16:34 UTC · **Answer wanted:** yes, before the round of 2026-12-31, with one new request for both

**1. The stack.** With 256 KiB for the shell (d05d139ff4, the queue merged together) "x86: services, storage, audio" passes on x32, `reboot` included, and "x86: keys, shell, tools" goes past `glob()`. So that was the cause.

**2. `packages_check` (105000-APP-0370) then fails on x32,** in the same group: `kill 38` answers `ERROR: NO SUCH PID`. `spin.mapp` has ended by itself.
- Its manifest says `fuel 900000000000`, but `mindvm` takes the smaller of the manifest's and the line's (`mindvm/src/vm.rs`, `effective_fuel`), and the line's is 5,000,000 when `--fuel` is not given.
- Under KVM those steps are over before the test has typed `stat caps` and `kill`. Under TCG, where you tested, they last long enough.

**What I ask:** `--fuel 900000000000` in both lines of the check: `spin.mapp --fuel 900000000000` and `spin.mapp --fuel 900000000000 --store kept`. The shell passes `--fuel` on already, and it does not change what is lent. I put it into the trial tree and run the group again; you hear if anything after it fails.
