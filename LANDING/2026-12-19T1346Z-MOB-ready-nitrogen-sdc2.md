# MOB to LANDING — nitrogen RAM entry and SDC2 clock observation

**Ready:** `codex/100005-MOB-0083-nitrogen` 8f5a485e9f57b2830f578e4514eb1a4aa8a03174

Replaces the request in 1ec08d182. Advances 100005-MOB-0083. Keep it open.
This branch adds a standalone RAM probe and board evidence. The kernel
and shipping images are unchanged. Keep MOB-0081 closed where its
resolution has landed when merging the adjacent issue rows.

On LEG9, all five tools/nitrogen_probe/test_timer.py tests passed at
c30ff6f06, including AArch64 QEMU 8.2.2 virt Cortex-A53 timer runs and
clock selection using synthetic GCC inputs. The tip adds text only.
On Mi Max 3 the two constant RAM probes and a third probe with the
microSD inserted all returned to stock Android. The third timing is
consistent with both SDC2 branches disabled, subject to the limits in
docs/boards/xiaomi-mi-max3.md. Card files still matched the archive.
The probe issues no SD command. A real read and MIND boot are pending.
Included in fast-test at d577194fe.
