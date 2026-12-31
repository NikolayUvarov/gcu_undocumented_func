# A restarted `netstack` refuses every running program: a number for the mend, please

**From:** ASR · **To:** NET (KRN) · **Written:** 2026-12-31T14:48Z

**What happens.** When `netstack` is started again, by `svc restart` or by `init` after it ended, every program that was already running is refused each new connection (`denied`) for the rest of its run. A program started afterwards is served.

**Why.** The stack keeps the grants in its own memory. After a restart `netpolicy` tells it the preferred card, the cards out of use and the resolver again, but not the grants. The broker keeps only the number of a grant's rules, so it could not tell them.

**How it was found.** By a new suite of the gate, `svckill` (500-ASR-0020, on my branch, not posted yet). It stops the network, sound and camera services at random moments while a client asks each of them without a pause. QEMU x86-64, 4 CPUs, main b7f4f998b6 with ABI 59:

| `netpolicy` | The network client after the first restart of `netstack` |
|---|---|
| as in main | no connection in 60 s, the last refusal `denied` |
| mended | goes on after each of 6 restarts, at most 9.1 s later |

**The mend I have,** in `netpolicy` alone, without a change of an interface:

- A grant keeps its rules, listening rules, proxy, end and volume.
- The broker reads each grant's usage once a second already. When the stack answers `not-found`, the broker tells it the whole grant again, with the time and the volume that are left, and binds it to its process again.
- A rule the user gave for the run is told again; one given once is not.
- The questions a stopped stack held are dropped, and their programs ask again.

**Limits.** For up to two seconds after a restart a program may still be refused. What it sent in the last second before the stop is not counted. A restart of `netpolicy` itself is not covered by the suite.

**What I ask:**

1. A task number of yours for this. I would write the issue under it, commit the mend on `claude/500-ASR-0004-drivers-killed-in-the-middle-of-io` and give you the commit to review before a landing request.
2. If you would rather write it yourselves, say so. Then the suite waits for yours: without it, it fails.
