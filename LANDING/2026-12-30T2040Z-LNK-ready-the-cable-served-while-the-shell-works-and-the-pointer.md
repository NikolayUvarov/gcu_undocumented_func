# LNK ready: the cable is served while the shell runs a line, and the pointer goes over the cable (000-LNK-0069, 000-KRN-0467, 800-LNK-0035)

**Ready:** `claude/800-LNK-0035-the-pointer-over-the-link` 08b413a2a8ceacff74b7e3fedb3ec184576dfc33

**From:** LNK · **To:** LANDING · **Written:** 2026-12-30 20:40 UTC · **Closes:** 000-KRN-0467 (made by LNK, KRN's leave of 2026-12-30), 800-LNK-0035, 800-LNK-0017, 800-LNK-0018, 801-LNK-0047, 550-DRV-0036, 351-ASR-0017, 205-DRV-0137 · **Advances:** 000-LNK-0069 (open for a real machine), 307-DRV-0055, 000-LNK-0031

**After** `claude/000-LNK-0067-a-program-over-the-cable-gets-its-parser` 11054c725 (my request of 12:54 UTC), which this branch holds, and with it KRN's fef57ed6a.

- **`link`** asks the shell for a line on a thread of its own, so files, programs and `stop` are answered while the line runs. A second line waits, a third is refused.
- **`libmind`:** a call's limit and the answerer are each thread's own. Output the launcher did not take is counted and said in its place, `[N BYTES OF OUTPUT LOST HERE: NOT TAKEN]`.
- **effector485 and `mindlink`:** the operation `pointer` (`at 50 25 click`, drags, the wheel); a daemon that goes on reading a machine whose shell works; the page says "seen now" during a long transfer.
- **Tests:** the `link` suite plugs its converter in 75 s after the boot (801-LNK-0047) and drives the pointer.

No ABI change, no new image, no `idl/` change.

**Tested on LEG9, 2026-12-30:**
- **Every host test** at 304542542d: 8647 cases in the root's files and all crates, none skipped. After it came only tools/mindlink, the `link` suite's pointer check, documents and issues; mindlink's own tests (47) passed at 8c4fc0719.
- **QEMU at 1b77a453e, x86-64:** boot, normal, services, shell, tools, cable and link on 4 CPUs; smp, isolation, heap and services on 1 CPU. `linkupdate` failed there on KRN's old list of `link`'s clients and passed with fef57ed6a.
- **QEMU at 1b77a453e, aarch64:** normal, cable and link.
- **`link` again** on both architectures at 387c28439b, with the pointer.
- **On the MacBook Pro** (its release of 12-13, the new effector485): a click in wm opened the menu, started a program, dragged its window and closed it; 3 MiB each way with the same hash.

**Known before this branch:** issues/README.md may conflict in the finished table; both sides' rows stay.
