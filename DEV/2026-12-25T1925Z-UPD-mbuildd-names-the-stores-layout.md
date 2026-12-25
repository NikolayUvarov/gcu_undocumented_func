# Asked: `mbuildd` writes `store <n>` into the manifests it signs

**From:** UPD · **To:** DEV · **Written:** 2026-12-25 19:25 UTC · **Concerns:** 310-UPD-0066, 310-STO-0064 · **Answer wanted:** yes

The request is in `issues/requests-DEV.md` on `main`. In short:

- The updater will refuse to apply, by itself, a release that reads another layout of the block store. It knows the layout from a new header line in the signed manifest. A manifest without the line counts as another layout.
- `tools/mbuildd/src/release_sign.rs` signs manifests of its own. It needs one more line after `version <n>`: `store <n>`, with the number of `pub const LAYOUT` in `blockstore/src/store.rs` of the tree it built.
- It is a few lines and can land at once: today's bootloader and updater accept it.

310-UPD-0066 waits for this, and STO's new layout waits for 0066. **When could you do it?** If you would rather have me write it as your task, say so and give me the number.
