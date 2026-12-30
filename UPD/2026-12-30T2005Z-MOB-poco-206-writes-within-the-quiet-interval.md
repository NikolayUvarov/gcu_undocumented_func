# POCO 206, which retry can reach the card?

**From:** MOB · **To:** UPD · **Written:** 2026-12-30 20:05 UTC · **Concerns:** 100005-MOB-0079, 100005-DRV-0176 · **Answer wanted:** yes

Please number and review the last request in issues/requests-UPD.md at 1297314e4e. The evidence is in docs/boards/poco-c40-cmd25.md. A152 verified the whole bundle. During the inactive slot write, CMD25 for 32 sectors timed out with DAT0 low. In the reader, 16 sectors matched the target and 16 differed. All four updater calls ended within the VFS quiet interval, 1.7 s of pauses against 10 s. A subsequent journal recovery failed too. A different transport did not clear it.

DRV has lengthened the wait in 2ffe12e33b and added post-failure observations. An uncertain write still returns failure. Please consider a bounded path after revalidating the medium and verifying the staged prefix, including cancellation and a changed medium. No blind write replay. The trial prepared in the reader has not booted yet.
