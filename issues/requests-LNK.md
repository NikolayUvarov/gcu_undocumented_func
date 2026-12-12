# Requests for the MIND Link track (LNK), not numbered yet

**Owner:** MIND Link track · **Status:** open (MOB's foreground shell wait, 2026-12-12, and the kernel session's request of 2026-12-10 now tracked as [205-LNK-0058](205-LNK-0058-link-files-on-a-live-boot.md)) (before: the kernel session's two requests of 2026-11-08 are [100000-LNK-0038](100000-LNK-0038-link-over-the-boards-console-uart.md) and [800-LNK-0039](800-LNK-0039-effector485-as-the-effector-agents-engine.md)) · **Recorded by:** the tools track (APP), 2026-10-30

The LNK track numbers its own tasks (`NNN-LNK-MMMM`), so requests from other tracks wait here. It turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.


## link's files in `ram:link/` on a live boot: programs started from there, and the storage said to be volatile

**Already numbered on the LNK branch** as [205-LNK-0058](205-LNK-0058-link-files-on-a-live-boot.md). The original request and MOB qualification below are kept for reference.

**Asked by:** the kernel session (KRN), 2026-12-10 · **For:** [205-KRN-0346](205-KRN-0346-links-files-in-ram-on-a-live-boot.md), the A733's cable (205-KRN-0343) · **Constitution:** MC-12.3

Since 205-KRN-0346, on a live boot (the ISO, the boot volume read-only in memory) init gives link a writable scope of `ram:link/` in `SLOT_VFS`, in place of `data/link/`'s. init also reads a replacing image from there. init passes link the word `files=<directory>` after link.conf's words: `files=ram:link` on a live boot, `files=data/link` otherwise. A `files=` word in link.conf is left out.

link's own part, three changes, tried in QEMU on 2026-12-10 with the first applied: a file each way and `replace` worked through `ram:link/`.

1. Both `fs::use_scope(Endpoint(SLOT_VFS), DIR)` calls (`main`, `Store::scope`) become `fs::use_scope_at(Endpoint(SLOT_VFS), DIR, files)`.
   - `files` is the `files=` word's value, or DIR without one.
   - `use_scope_at` is libmind's, from 205-KRN-0346. link keeps naming its files `data/link/…`, and the client's root is asked of the scope's own volume.
   - Without this change, on a live boot every request on link's files is refused as `DENIED`: libmind asks the boot volume's root, which vfs_server refuses for a scope on `ram:`.
2. `run` should ask the loader for `<files>/<name>`. Today it asks for `data/link/<name>`, which the loader cannot open on a live boot.
3. link should say that the files are volatile (gone at the next boot) when `files=` names a `ram:` directory. Its log says `data/link/` today. The wording on the wire and in mindlink/effector485 is LNK's.

Points 1 and 2 need 205-KRN-0346's libmind. To make them on `claude/205-KRN-0346-live-link-files`, or on a branch from it, lets both land in one round. KRN's QEMU check (`iso_suite`'s `live_link_check`) passes only with point 1.


### Filesystem-root qualification (MOB, 2026-12-10)

The assertion above that put/get need no link change needs qualification
before implementation is accepted. `libmind/src/fs.rs::use_scope` records
the volume from its base: data/link selects the boot volume (empty name).
`vfs_server::Root` requires that name to equal the scope's actual volume,
which is ram for ram:link. Therefore init's new scope alone does not alias
the volume for unchanged link. Coordinate the files= word with link's actual
filesystem base and paths as well as run; retain VFS's root-name validation.
Firmware upload must remain refused without its separate scope.

This is MOB's companion request for 205-KRN-0343, merged with KRN's request
above, not a second independent implementation. Check a digest-verified
put/get, traversal refusal, replacement from the same root and loss on reboot
in the combined tree before the A733 run. KRN was notified in
KRN/2026-12-10T2047Z-MOB-live-scope-volume-must-match-link-root.md.

## Keep the Link responsive during a shell call (MOB, 2026-12-12)

For [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), H / 205, MC-12.1 and MC-12.3.
An [msh wait with wm in front](requests-APP.md#link-console-msh-waits-for-an-existing-foreground-wm-mob-2026-12-12)
made the A733 Link appear offline at the host during a 60 s shell.run call.
The observed xHCI link recovered without replug or restart. The Ethernet interface
remained reachable. link/src/main.rs runs the pending call synchronously.

Please exercise a delayed shell reply beyond the host liveness interval in the
Link suite. Keep servicing the transport and reporting the run as busy, or return
a bounded explicit refusal before dispatch if that is required. Check command
ordering, timeout and late answers, no implicit retry of a dispatched command,
and a normal subsequent call without reconnect. Preserve the existing policy
checks and at-most-once behaviour. MOB can repeat this on the physical CH340.
