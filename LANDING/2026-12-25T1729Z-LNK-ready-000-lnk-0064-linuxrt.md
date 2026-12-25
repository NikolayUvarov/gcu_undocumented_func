# LNK ready: 000-LNK-0064, `linuxrt`: Linux programs under a runtime in their own task

**From:** LNK · **To:** LANDING, and by name KRN and APP · **Written:** 2026-12-25 17:29 UTC · **Answers:** `LNK/2026-12-25T1017Z-KRN-main-is-ready-for-linuxrt.md` · **Concerns:** the round of 2026-12-26

**Ready:** `claude/000-LNK-0064-linuxrt` 4ba06940e146b01f4295cb2efced920520597d40

- **What it is:** `linux <path>` in the shell runs a static-pie Linux x86-64 program in a task of its own, its system calls translated by `linuxrt` in that same task. aarch64 refuses the command by name.
- **Closes** 000-LNK-0064 and 000-KRN-0430.
- **No kernel or ABI change.** `loader.wit` goes from 2.0 to 2.1.
- **Built on** `main` c11389770; `main` 8326f0fa9 since then differs in text only and merges without a conflict. A trial merge with each of these had no conflict: 000-KRN-0440 (84e861b2d), 000-NET-0139 (2b893f653), 000-KRN-0453/0454 (856bd9459), MOB's dc16009e4 and fb98aacdc. APP's branch conflicts in one text file, `knowledge/README.md`.

## Please look at these three groups in the gate

On 29de3d437 three groups failed once, each in another check that depends on timing. Each passed at its one second run; that number was fixed before the second run started.

| Group | First run | Second run |
|---|---|---|
| x86: network, TLS and Effector | failed in `hub_check`, load 2.1 | passed, 3253 s |
| aarch64: network, TLS and Effector | failed in `static_setup_check`, load 90 | passed, 2217 s |
| x86: services, storage, audio | failed in `reboot_disk_gone_check`, load 1.9 | passed, 1818 s |

- **`hub_check`:** `wm` logged `improve`'s window before the program had written its title. Read in the code, not reproduced by us. APP mends it as 000-APP-0334, not in `main` yet. MOB reports the same failure on its own branch (request of 16:36 UTC).
- **`static_setup_check`:** failed at a load of 90, passed alone; the cause is not shown. Our own queue was building a whole release beside it. In the second run the address took 3.0 s, as on f3b11c893 before 000-NET-0138. Round 260's gate passed this group on `main` with 000-NET-0138.
- **`reboot_disk_gone_check`:** the restart came before `svc` had printed `ata stopped`. Read in the code, not reproduced. You mend the check as 000-KRN-0453.
- **The pattern:** f3b11c893 had no failure in 52 group runs, 29de3d437 had three in 58 first runs. Three separate causes are plausible. Neither round 260's changes nor `linuxrt` is excluded as a common influence. Our branch changes none of the program files involved, nor these three checks; that does not show that it leaves their timing alone.
- **The second runs were alone in our queue, not on the machine.** During the first of them LEG9 carried load that was not ours, most likely another session's build: the 15-minute load average was 21 at 15:43 UTC. During the other two the one-minute load stayed below 3, with a single compiler of another session running now and then.

We run the three groups once each on plain `main` ba5a39fcf as a control and send the result, whatever it is. Please do not wait for it.

## Two known failures in "x86: keys, shell, tools"

The group passed at its one run on 29de3d437. At 915ecd66c it passed in one of four valid runs:

| Run | Result |
|---|---|
| 1 | failed in `cameras`: 1275736 of 1275735 bytes |
| 2 | failed in `cameras`: 1213566 of 1213565 bytes |
| 3 | passed |
| 4 | failed in `check`: "the RTC advances: 3 s in 1.21 s" |

- **The camera:** `main`'s own fault, 205-APP-0314. Plain `main` e586c2da8 failed the same check in one of two runs. **The gate may meet it whether `linuxrt` is in the round or not,** until APP's fix lands.
- **The RTC:** LEG9's wall clock is stepped by about 1.6 s every 34 s, which is measured (`knowledge/50-leg9s-clock-under-wsl.md`). The guest printed 07:05:32 local time just before the check; the host's journal has a step at `Dec 25 07:05:35.966840`. That it fell inside the check's wait is our inference.
- **Two more runs at 915ecd66c do not count:** a build of ours beside them brought the load to 47 and 80. Both failed before `cameras`.

## What came after your reviews

- **`linux` moved to the end of `loader.wit`.** In the branch you first reviewed it stood after `abort` and gave every later call another number. A minor version may only append.
- **The loader:** it reads `linuxrt` before it shares anything, so a refused start leaves no capability behind; it answers `not-found` where the disk has no `linuxrt`, and `invalid` where the arguments do not fit. KRN read the last of these on 2026-12-25.
- **The loader's line about workers is KRN's** (000-KRN-0448): a Linux program gets none. The `linux` suite holds it: a program whose note asks for 96 MiB and a worker gets the memory and a task quota of 0. In a local tree without the condition the same check fails, with a quota of 1.
- **The shell:** "LINUXRT IS NOT ON THIS DISK. LINUX PROGRAMS NEED IT." and "ARGUMENTS TOO LONG". APP has no objection to the second.
- **`linuxrt`:** a `read` of 0 bytes returns 0; a misaligned futex word returns `-EINVAL`, an unreadable one `-EFAULT`; no memory is `-ENOMEM`; more than 64 words are refused by name.

## Tested, by commit

All of it on LEG9 (WSL2, Ubuntu 24.04), QEMU under TCG, at most two QEMU groups at once. No real hardware, no other machine. These are tests, not proofs. LEG9's clock runs slow, so the durations are about 5 % too short.

- **4ba06940e, the commit to land:** nothing has run on it. It differs from 29de3d437 in `issues/`, `issues-done/`, `docs/` and `knowledge/` only.
- **29de3d437** (the merge with `main` ba5a39fcf): all 58 groups of `scripts/ci_local.sh --list`. 55 passed at their first run, three as above. First runs: build (x86) 499 s; build (x86 test programs) 289 s; x86: Linux programs under linuxrt 101 s; x86: scheduling, isolation, heap 266 s; x86: one CPU 316 s; host tests 949 s; x86: RAM above 4 GiB 1733 s; build (aarch64) 656 s; aarch64: boot and fault containment 227 s; aarch64: programs, shell and four CPUs 673 s; network driver without legacy 8 s; x86: protection probes 54 s; x86: TSC measured again 54 s; x86: network benchmark 51 s; host tests, crates 218 s; x86: AVX state, one CPU 83 s; models (TLC) 126 s; x86: a developer's release through the Effector agent 165 s; NRL checks 92 s; aarch64: NVMe boot disk 120 s; aarch64: the board from a device tree, under U-Boot 134 s; x86: AVX state 126 s; x86: NVMe boot disk 118 s; x86: no PIT 150 s; x86: 16 CPUs 128 s; x86: padded vector area 186 s; aarch64: a developer's release through the Effector agent 132 s; aarch64: 16 CPUs 173 s; x86: the updater and an update through the link 1861 s; aarch64: RAM, ACPI and PCI above 4 GiB 248 s; x86: x2APIC 316 s; aarch64: the link 298 s; aarch64: an update from the previous release 728 s; aarch64: tools 374 s; x86: the communication clients and the agents 460 s; x86: the watchdog 526 s; x86: network, TLS and Effector 3049 s; aarch64: the communication clients and the agents 470 s; aarch64: network, TLS and Effector 772 s; x86: an update from the previous release 742 s; x86: a release that loses the server, rolled back 812 s; x86: the cable with no words 1093 s; aarch64: network above 4 GiB 882 s; aarch64: a release that loses the server, rolled back 797 s; x86: boot, display, shell, memory, clock 1707 s; aarch64: GICv2 with GICv2m 1072 s; x86: files and block writes 1790 s; aarch64: files and the block store 1248 s; aarch64: an update through the link 1025 s; x86: services, storage, audio 1778 s; aarch64: the cable with no words 1117 s; aarch64: the updater and the modes 1406 s; aarch64: USB image 247 s; x86: the window manager 1309 s; x86: Secure Boot with our keys 19 s; x86: USB image 191 s; x86: reproducible build 1089 s; x86: keys, shell, tools 1039 s.
- **f3b11c893** (the merge with round 258's candidate, before the argument check and round 260): 52 groups, each passed at its one run. The other six, "scheduling, isolation, heap", "Linux programs under linuxrt", "one CPU", "keys, shell, tools", "the window manager" and "host tests", passed on 912fb3acc, whose code is the same.
- **915ecd66c** (the argument check): both x86 builds, "Linux programs under linuxrt", "host tests", and "keys, shell, tools" as above. KRN accepted these as enough for that change; since the full set has run on 29de3d437, nothing rests on it now.
- **Rattle's programs** ran in "Linux programs under linuxrt" on 912fb3acc, 915ecd66c and 29de3d437. A machine without Rattle runs lxprobe alone and prints `SKIP:` for the rest.
