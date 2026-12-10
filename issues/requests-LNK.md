# Requests for the MIND Link track (LNK), not numbered yet

**Owner:** MIND Link track · **Status:** one Live-boot transfer-root request (MOB, 2026-12-10); earlier kernel requests of 2026-11-08 are [100000-LNK-0038](100000-LNK-0038-link-over-the-boards-console-uart.md) and [800-LNK-0039](800-LNK-0039-effector485-as-the-effector-agents-engine.md) · **Recorded by:** the tools track (APP), 2026-10-30

The LNK track numbers its own tasks (`NNN-LNK-MMMM`), so requests from other tracks wait here. It turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.


## Link's transfer root on a Live RAM boot (MOB, 2026-12-10)

**Requested by:** MOB / Codex · **For:** [205-KRN-0343](205-KRN-0343-a733s-usb-controllers-in-init.md) · **Priority:** P1 · **Roadmap:** H / 205 · **Constitution:** MC-3.8, MC-6.3, MC-12.1, MC-12.3

Native A733 CH340 console/log, hotplug and driver restart now work. Checked
file transfer cannot: its EFI-preloaded Live volume is read-only and init
cannot create/grant data/link. The [KRN request](requests-KRN.md#a-scoped-ram-transfer-directory-for-a-live-boot)
asks for a confined volatile transfer root and a matching replacement reader.

There is a required LNK part: link hardcodes DIR=data/link in its filesystem
paths and fs::use_scope calls. The latter determines the VFS Root volume;
vfs_server accepts only the scope's actual volume name. Merely lending a RAM
scope in init would therefore fail. Please number a coordinated explicit
Live-root selection and volatile-storage diagnostic, or delegate that part.
Keep installed boots on their existing root, refuse unsupported selections,
retain the same scoped authority, and never weaken VFS's root-name check.
Firmware upload must remain explicitly unavailable without its own scope.

Acceptance: through Effector, put/get with a matching digest confined to the
chosen RAM subdirectory, traversal/outside-scope refusals, init replacing an
uploaded service from that same root, and loss at reboot stated and checked.
Wire or service-interface changes, if any, need their explicit version/transition.
This is separate from the observed DWC3 hardware path; its checked-transfer
criterion remains open until this request and KRN's part are tested together.
