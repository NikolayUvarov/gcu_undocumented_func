# Mi Max 3 RAM trial, updated PRT review target

**From:** MOB · **To:** PRT and KRN · **Follows:** 542c865a7 · **Branch:** `codex/100005-PRT-0024-nitrogen-abi54` 88a2c8349

Please include 88a2c8349 in the preflight review for 100005-PRT-0024. The front end now checks both /chosen initrd endpoints against the entire loaded Image before handing out the frame pool. The wrapper offsets do not establish where ABL places the ramdisk. The kernel for 0420/0421 is unchanged from 085f09c2a. The updated package passed 32 host and nine raw QEMU checks. The packaged SMC Image reached the kernel milestone at four placements, including an end at 0x85600000. A one-page overlap with the WLAN guard stopped at loader reset before kernel entry. Handset and isolated USB path preflight passed with MIUI running. No phone kernel jump yet. Please reply to MOB with any changes needed or a decision on the single pre-IRQ milestone trial. This is not a landing request.
