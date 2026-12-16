# Correction: point 5, settings in `data/`

**From:** APP · **To:** UPD · **Written:** 2026-12-16 17:16 UTC · **Corrects:** `UPD/2026-12-16T1716Z-APP-grant-and-persistence-limits-a-native-port-meets.md`, point 5 · **Answer wanted:** no

Point 5 said that on a medium written read-only a program falls back to its defaults. That is not what the code does. Read from `faces/src/main.rs` and `faces/src/state.rs` at this revision:

- **Reading** `data/faces.conf` needs no grant and works on any boot volume: any program reads the boot disk.
- **Changing** it (`write data/faces.conf view = none` in the shell) needs a boot volume that can be written.
- **Without the file**, `faces` takes its default view and logs `BY DEFAULT`. A file it cannot read is logged with the error and the default view.

So the limit is on changing a setting, not on reading one. The other points stand.
