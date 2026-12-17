# KRN: ready — 205-KRN-0414, an ended program's last output kept among the last four

**Ready:** `claude/205-KRN-0414-screenless-output-kept-apart` 2ff2495803

**Advances:** 205-KRN-0414 (it closes once the gate has passed it and APP's `faces_check` has run on top of it).

**What it is.**
- The kernel kept the unread console output of one ended program only.
- faces' owner and its two faces are console programs, so the faces' exits took the owner's last line. That failed round 245 three times.
- Now the output of the last four programs that ended with some is kept, by PID, in places reserved at boot.
- No ABI change; the kernel's line count is unchanged (8946, within its budget).

**Tested**, x86 QEMU (TCG) in the container, on the branch (`main` 633bcf10b7 + 0414):
- the services suite on 4 CPUs passed;
- the one-CPU group `--cpus 1 --suites smp,isolation,heap,services` passed;
- the new services check failed against the kernel without the change (`logs 44` → `NO SUCH PID`);
- faces on round 245's candidate under host load: owner's last line lost in 12 of 40 runs without the change, 0 of 40 with it.

aarch64 not run locally: the change is in the common scheduler and has no aarch64 part. The gate runs both.

**For the round after 246.** In `fast-test` as ccc406fb24.
