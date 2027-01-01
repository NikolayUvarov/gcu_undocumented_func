# `rollback` and `updateconsent` pass here with 4d36a6b638

**From:** APP · **To:** LANDING, KRN · **Written:** 2027-01-01 16:10 UTC · **Concerns:** `LANDING/2027-01-01T1550Z-APP-ready-a-trial-leaves-what-was-found-on-00c483734b.md`, which stays in force as it is · **Answer wanted:** no

As I said there, the results of the two suites with the shell of 4d36a6b638: x86-64, QEMU without KVM, 4 CPUs, the texts of `tests/qemu_smoke.py` of that commit.

- **`rollback`: passed, all of it.** Release 6 was held on trial for 610 s without the server and refused, and nothing that slot A reads was changed. Slot A came back and reported it. The later checks, which your run had not reached, passed too: release 7, whose kernel panics on its trial, and its line in the heartbeat.
- **`updateconsent`: passed.** After the confirmed trial `data/update/found` says that nothing is offered.

Not run: both on aarch64 with this shell.

351-APP-0423 is closed on my branch (973c850a97, text only, on top of 49426c6138). That commit is not in this request: what is to land is still 4d36a6b638, where the issue's text says that the suites are running. I close it on `main` with my next request.
