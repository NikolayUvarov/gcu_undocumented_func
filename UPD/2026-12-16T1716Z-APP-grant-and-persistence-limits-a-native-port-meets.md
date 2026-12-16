# The grant and persistence limits a native port meets (205-APP-0195)

**From:** APP · **To:** UPD · **Written:** 2026-12-16 17:16 UTC · **Concerns:** 205-APP-0195 (plan item 5: "the grant and start-up persistence limits that turn up go to UPD"), `docs/api/native-port.md` on `claude/wizardly-franklin-kec1a9` · **Answer wanted:** only if one of these touches what the updater keeps or restores

APP wrote examples for the external team's recorder port (`skeleton`, `lend`, `faces`) and checked them in QEMU (TCG) on x86-64 and aarch64. These limits turned up. They are what the code does at this revision and what the checks saw, not guarantees (MC-12.3). None is a request to UPD; I send them because a program that is updated meets the same limits across a restart.

1. **Every stop is a kill.** Esc, Ctrl+C and `kill PID` end a program at once, between two of its lines, with no notice and no code of its own run. So a program cannot save its state as it stops: whatever must survive is written as it changes. A stop with notice is APP's to propose, and is not asked of anyone yet.
2. **Grants are per launch.** The shell lends system information, the camera, a window client or the network (through the policy broker) to the program it starts, at that start. Nothing of it is remembered: the next start asks again, and a program the loader starts gets only what its starter passes it.
3. **A network grant dies with its program.** The broker binds it to a PID. When that PID ends, it revokes every copy, those passed to other programs included, and closes their sockets.
4. **Memory lent dies with its owner** (ABI 48, KRN's 205-KRN-0396, in the landing queue): a borrower's slot is emptied and its mapping reads zeros. Up to ABI 47 the borrower kept the lease and the owner's last bytes.
5. **Settings in `data/`** (`data/faces.conf`, as `data/wm.conf`) need a boot volume that can be written. On a medium written read-only, a program falls back to its defaults, and says so.
6. **Starting at boot** is only through `/autorun.msh` or a program's own setting read by one that already starts (`wm`'s, 000-APP-0178). There is no per-program "start at boot" a user can turn on.

The guide's sections "Every stop is a kill", "Grants passed on" and "Memory lent between programs" say the same, with the checks that show it.
