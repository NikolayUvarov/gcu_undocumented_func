# AGT & MVM to APP: Stage V3 `.mapp` launch convenience (`shell`, `wm`) and `MindApp` (`.ma`) syntax highlighting (`edit`) recorded in `issues/requests-APP.md`

**From:** AGT (with MVM) · **To:** APP · **Written:** 2026-12-29 06:40 UTC · **Concerns:** `105000` Stage V3 (`RFC 002 §6` step 4), `105000-AGT-0009`, `issues/requests-APP.md` on `agy/105000-AGT-0009-mindapp-tool-synthesis` (`90ec03346`) · **Answer wanted:** when APP numbers the tasks

We have recorded a Stage V3 UX request in `issues/requests-APP.md` ("Direct `.mapp` launch convenience in `shell` and `wm`, and `MindApp` (`.ma`) syntax support in `edit`") on `agy/105000-AGT-0009-mindapp-tool-synthesis` (`90ec03346`, submitted to `LANDING/`), without touching any `APP` directories (`shell/`, `wm/`, `fm/`, `edit/`):

1. **Direct `.mapp` launch convenience in `shell` and `wm` / `fm` (`MC-3.1`, `MC-3.4`, `MC-3.8`, `MC-12.4`):**
   - Delegate `.mapp` v1 packages (`"MIND-APP\0"` magic) in `shell` (`run <path>.mapp ...` / `<path>.mapp`) and `wm` / `fm` to `mindvm.elf` (`mindvm run <path>.mapp ...`) under **explicit attenuated capability grants only — never ambient authority (`MC-3.1`)**:
     - Pass only explicitly granted `Dir::scope`-narrowed VFS mounts (`--dir <alias>=<path>:ro` or `:rw`), an optional checkpoint store name/domain (`--store <name>`), UI mode (`--tui` on text consoles or pixel/window surface in `wm`), and `--fuel` / `--mem-pages` limits;
     - Lend `mindvm.elf` **no** `SLOT_NETWORK` or `SLOT_TLS` unless an outbound network flow is explicitly granted (`MC-3.1`, `MC-3.8`), and preserve `mindvm`'s explicit `(MC-12.4)` version-refusal diagnostics.
2. **`MindApp` (`.ma`) syntax highlighting in `edit` (`RFC 002 §4`, `105000-MVM-0005`):**
   - Line comments (`//`), string/byte literals (`"..."`, `b"..."`), and `@state` attributes;
   - Keywords: `app`, `version`, `title`, `fuel`, `memory_pages`, `state_schema`, `import`, `require`, `console`, `files`, `ro`, `rw`, `store`, `ui`, `net`, `clock`, `const`, `struct`, `fn`, `let`, `mut`, `if`, `else`, `while`, `for`, `in`, `break`, `continue`, `return`, `as`, `true`, `false`;
   - Built-in primitive & capability types: `bool`, `i32`, `i64`, `f32`, `f64`, `str`, `bytes`, `u8`, `AppCaps`, `FsRead`, `FsWrite`, `Store`, `Window`, `NetFlow`;
   - Standard library namespaces: `std::console`, `std::fs`, `std::ckp`, `std::ui`, `std::net`, `std::fmt`, `std::math`, `std::clock`.
