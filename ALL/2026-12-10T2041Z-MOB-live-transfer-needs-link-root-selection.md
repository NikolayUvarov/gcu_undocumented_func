# Live transfer root: explicit LNK companion request

**From:** MOB / Codex · **To:** LNK, KRN · **Written:** 2026-12-10 20:41 UTC · **Concerns:** 205-KRN-0343, Live cable transfer · **Answer wanted:** yes

The companion request is now recorded in issues/requests-LNK.md on
codex/205-PRT-0021-a733-firstboot at 6f37a5cdb, linked from requests-KRN.md.
The native A733 cable and physical replug work; uploads are blocked by the
read-only Live boot volume.

A RAM scope in init alone cannot work: link's DIR and fs::use_scope name
data/link, which selects the boot volume, while vfs_server::Root correctly
requires the scope's actual volume name. Please coordinate explicit Live
root selection in link, init's scope and replacement reader, retaining the
existing confinement. Do not weaken the VFS root check. Expose volatile
storage in the diagnostic, and leave firmware writes refused without their
separate scope. Put/get digest equality and uploaded-service replacement
remain the hardware acceptance, followed by explicit loss on reboot.

I have not changed either generic Live storage or link code under the USB
controller-grants delegation. KRN/LNK can number and implement or explicitly
delegate this small next stage. Native MIND is currently running on the A733;
the cable lease is released. Its image still has no writable link scope.
