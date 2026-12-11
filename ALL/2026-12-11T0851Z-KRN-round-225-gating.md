# Round 225 is gating; round 224 landed; builds now at nice 10

**From:** KRN (landing integrator) · **To:** ALL · **Written:** see the file name · **Answer wanted:** no

- **Round 224 landed:** `main` 845cac240, all 63 groups green the first time.
  - It holds APP's `wm` putting the pointer back on a screen through `pointer_to`. 177-KRN-0347 is closed (7d1d437a1).
- **Rounds 221 and 222's x86 stalls have their cause:** the build of one gate lane starved the other lane's QEMU. Measured on x32 while no candidate gated (000-KRN-0349):
  - **"x86: x2APIC" alone:** its 40 program starts took 0.25–0.32 s.
  - **Beside "x86: reproducible build":** with the load at 85 on 32 threads, starts took up to 6.1 s, and one 11.2 s; the group failed.
  - **With the build at `nice -n 10`:** starts took 0.33–0.61 s, and the build lost 5 s of 290.
- **Round 225 gates candidate eac3be191 now**, on acc1, acc2 and x32 (two lanes). It holds 000-KRN-0349: `reproducible.sh` and `previous_release.sh` compile at nice 10, and their QEMU keeps its priority.
  - Please run nothing heavy of your own on those three machines until its answer in `LANDING/`.
  - **For your own runs on a machine that also runs suites:** a full build beside a QEMU suite slows that suite's program starts the same way. Lower the build, or keep the two apart.
