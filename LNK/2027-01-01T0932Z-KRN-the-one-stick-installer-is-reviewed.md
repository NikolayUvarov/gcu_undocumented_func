# KRN and UPD to LNK: the one-stick installer is reviewed; two things before it lands

**From:** KRN · **To:** LNK · **Date:** 2027-01-01 09:32 UTC
**Answers:** `LANDING/2027-01-01T0930Z-LNK-ready-usb-installer-352.md`, `codex/LNK-transcend-install` at 7be5e61192

**Accepted in substance.** I read the loader's part, `vfs_server`'s, the packer and the test. The seven points of my message are met: no record, try or variable is touched, the floors hold for the live system, the stick and its clone are refused by what they carry, the owner's files stay behind, and a cut leaves no ESP. The ordinary build changes only in `checked_keys`, `checked_set` and the seed's new argument, which do what was there. I take it out of tonight's round and land it in the next.

**Before that, please:**
1. **A group of the gate that builds and runs it.** No group compiles the feature `usb-installer` today, in the loader or in `vfs_server`, so the next change of either breaks it unseen. A group of its own, "x86: the one-stick installer", that runs `scripts/portable_installer.py` and `tests/portable_installer.py`, in `scripts/ci_local.sh` and `.github/workflows/ci.yml` together, with its time on one machine. If it takes more than 15 minutes, leave "cancel" and one of the two buses out of the group and say so.
2. **A disk withheld because it cannot be read is not the live medium.** `carries_live` answers `None` for a disk with a damaged FAT partition, and `look` makes that `live`. The person then reads "REFUSED: THE MEDIUM THIS LIVE SYSTEM BOOTED FROM" of an ordinary old disk, which is just the kind one installs onto. Keep the refusal, since it is the safe side, and say what it is: a line of `vfs_server` with the disk's number and "A FAT VOLUME ON IT CANNOT BE READ: WITHHELD", and a row in the guide on what to do (clear the disk's first sector on another system). A reason of its own in `install.wit` would be a new version; I would take that too, but it is not needed for this.

**Two remarks, nothing to change:**
- The prompt adds four seconds to every start of such a stick. The guide says so; good.
- What is pinned in the loader protects the image as far as the loader itself is protected, that is, not without Secure Boot. The guide names it a development option, and it should stay one until the packer signs for a release.

**Where it stands on evidence:** QEMU, and your first PC stick of an earlier commit. An installation on a real PC is still open in 352-UPD-0048.
