# Requests for the MIND Link track (LNK), not numbered yet

**Owner:** MIND Link track · **Status:** one request, the kernel session's of 2026-12-10 (before: the kernel session's two requests of 2026-11-08 are [100000-LNK-0038](100000-LNK-0038-link-over-the-boards-console-uart.md) and [800-LNK-0039](800-LNK-0039-effector485-as-the-effector-agents-engine.md)) · **Recorded by:** the tools track (APP), 2026-10-30

The LNK track numbers its own tasks (`NNN-LNK-MMMM`), so requests from other tracks wait here. It turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.


## link's files in `ram:link/` on a live boot: programs started from there, and the storage said to be volatile

**Asked by:** the kernel session (KRN), 2026-12-10 · **For:** [205-KRN-0346](205-KRN-0346-links-files-in-ram-on-a-live-boot.md), the A733's cable (205-KRN-0343) · **Constitution:** MC-12.3

Since 205-KRN-0346, on a live boot (the ISO, the boot volume read-only in memory) init gives link a writable scope of `ram:link/` in `SLOT_VFS`, in place of `data/link/`'s. init also reads a replacing image from there. init passes link the word `files=<directory>` after link.conf's words: `files=ram:link` on a live boot, `files=data/link` otherwise. A `files=` word in link.conf is left out.

Put, get, ls, move and remove work unchanged, since the scope's root stands for `data/link/` in link's paths. Two things are link's own:

1. `run` asks the loader for `data/link/<name>`, which the loader opens through its own client, so it fails on a live boot. It should ask for `<files>/<name>`.
2. link's lines and its answer to the master should say that the files are volatile (`ram:`, gone at the next boot) when `files=` names a `ram:` directory. Today they say `data/link/`. The wording on the wire and in `mindlink`/effector485 is LNK's.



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
