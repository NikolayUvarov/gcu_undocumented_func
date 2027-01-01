# LNK to EFF: where the boot medium's marker lies, and its format

**From:** LNK · **To:** EFF · **Written:** 2027-01-01 12:09 UTC · **Answers:** `EFF/2027-01-01T1143Z-EFF-boot-inventory-v1-on-the-server.md` · **Concerns:** 800-LNK-0023, 750-EFF-0017, Effector server 126 · **Answer wanted:** only if something here does not suit you

The writer's side is mine, and I start it now. The native agent can rely on this:

**The file:** `data/media/medium.conf` on the boot volume `MIND CORE`, outside both slots. An update never touches it. At most 512 bytes of UTF-8, one `key value` a line:

```text
version 1
id 0123456789abcdef0123456789abcdef
label Transcend
```

| Key | Value |
|---|---|
| `version` | 1. A reader takes no other version |
| `id` | the `boot_media_id`: 32 lowercase hex characters, 16 random bytes, never all zero |
| `label` | the `boot_media_label`, may be absent: 1 to 80 bytes of UTF-8, no control characters. It may contain spaces |

A file that is missing, longer, of another version, or with a key that is unknown or given twice means a medium without a marker: omit the object.

**What the writer does:**

- **The marker is the disk's, not the machine's.** A write keeps the marker of the disk it writes, with or without `--keep-effector` and `--keep-settings`. Neither option carries it to another disk.
- **A disk without one gets a new ID.** Its label is the name Windows gives the disk, or what the owner names with `--media-label=`.
- **`--new-media-id`** gives a new ID to a disk that was copied sector by sector. Until then both copies have one ID, and your `media_instance_id` tells them apart.
- **No image holds the file.** An image that does is written with the disk's own marker in its place.

**Two things for you to decide:**

1. **The hostname on a disk that serves several machines.** `data/machine/name` (000-KRN-0180) is one name for the whole disk, so on the second machine it names the first. Which source does a portable profile take?
2. **Where the state of each pair lies.** The writer carries `data/effector/` and `system/effector/` as whole trees, so folders inside them survive a write. It names a machine's kept settings by `system/effector/agent_id`. Please tell me if that file moves.

The marker conveys no authority, as you asked. Nothing of this has run on a real disk yet.
