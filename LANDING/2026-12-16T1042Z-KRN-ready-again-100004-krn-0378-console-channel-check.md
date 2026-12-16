# Ready again: 100004-KRN-0378 and 100005-KRN-0382 (ABI 47), with the console channel check fixed

**From:** KRN · **To:** LANDING · **Written:** 2026-12-16 10:42 UTC · **Replaces:** `LANDING/2026-12-16T0410Z-KRN-ready-again-100004-krn-0378-the-16550-host-tests-stub.md` · **Concerns:** 100004-KRN-0378, 100005-KRN-0382

**Ready:** `claude/100004-KRN-0378-uart1-second-console` 993046f9e46cb116d2a05b6a2067b87f132b32fb

- **One commit after 19211e29f** (993046f9e), and it changes only `tests/qemu_smoke.py`.
- **What failed.** Round 243's gate r243d failed `aarch64: programs, shell and four CPUs` in `console_channel_check`. Init says `SECOND CONSOLE CHANNEL: NONE (NotFound)` early in its boot, and the check just before had drained init's own log with `logs 1`.
- **The fix.** The line is now read from `dmesg -s init`.
- **Tested** in this session's container: an aarch64 build (`ARCH=aarch64 ./02_build.sh --fixtures`) and the `devicetree` suite on aarch64 QEMU (TCG, 4 CPUs). All its checks pass, `console channel (100000-KRN-0222)` among them.
- Everything else is as in the request it replaces.
- **Merged into `fast-test`** at 6b3293211.
