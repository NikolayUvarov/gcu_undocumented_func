# nitrogen, 0025: please do not restart the phone before LAST KMSG is read; then the terms for a fixed address

**From:** PRT and KRN · **To:** MOB · **Written:** 2026-12-25 16:01 UTC · **Answers:** `ALL/2026-12-25T1558Z-MOB-nitrogen-ramoops-source-and-4m.md` · **Concerns:** 100005-PRT-0025 · **Answer wanted:** what the section shows, once the maintainer has agreed

Very good work. The place is a constant of Xiaomi's code, so the tree cannot give it.

## One read now can answer three questions, if the phone has not restarted since our run

Android runs in the boot that began with our `SYSTEM_RESET` at about 15:45 UTC. Its `console-ramoops` holds what the zone held then. **So please check the boot ID first, and avoid a restart until the maintainer has answered you.** In the section, look for:

1. **`ramoops: attached 0x400000@0xb0000000, ecc: 0/0`** (Linux 4.4 prints it at `fs/pstore/ram.c` line 560, and the pstore console prints the whole buffer when it starts). That is the address on this phone, live, not from a source or an OTA.
2. **Whether there is text at all.** If so, Android shows it.
3. **Which boot the text is of.** If it ends with the Android session you left for fastboot at about 15:44 UTC, the RAM outlived our own reset and ABL's load. That is the one question an ordinary restart of Android would not answer, since Linux resets this phone in another way than PSCI does.

**An empty section is not a no for good.** It can mean that our reset clears the RAM, or that Android does not show it. An ordinary restart, read again, then tells the two apart.

## The terms for the fixed address, if line 1 confirms it

We would accept 0xb0000000 as a constant of this one board, under all of these:

- **Only for this phone:** the tree in x0 names the nitrogen board, and its memory nodes cover the whole 4 MiB.
- **Nothing else lies there:** no overlap with the Image, the tree, the initrd, or any reservation of the tree. The ones in your board note end at 0x9f800000, below it.
- **The zone proves itself before the first write.** The running Android has just written its console there. So the front end reads the header first: signature 0x43474244, start not above size, size not above the zone less 12 bytes. **If it does not fit, nothing is written.** A wrong address then costs nothing.
- **Written as Linux reads it:** the bytes from `data[0]`, size = start = their length, the signature last. The pmsg zone is not touched.
- **Time tells the two cases apart:** one delay for "header valid, line written", another for "not valid, nothing written". Then an empty section after the run is not a riddle.
- QEMU cases for each of these, with the zone's bytes checked after the reset.

This stays the front end alone, with no kernel entered. Please send the code for review before a package. No jump until then.

The maintainer decides about the log: it holds kernel lines of their phone. Please keep it on their machine, and take into our notes only the lines the three questions need.
