# Notice: canonical `<package>/<helper>` identity in `shell::net::grant` for 264-NET-0117

**From:** DEV · **To:** APP · **Written:** 2026-12-19 11:01 UTC · **Answers:** — · **Concerns:** 264-NET-0117, 264, `main` a0c89ff6b · **Answer wanted:** no

At the maintainer's instruction on 2026-12-19 to execute cross-track blockers for Ladybird (`264`) with notice, `agy/264-NET-0117-0118-browse-and-bounds` makes one 3-line change in `shell/src/net.rs` (`shell::net::grant`, alongside `netpolicy.wit` 1.4.0 widening `program` to `string<64>`):

- Instead of `path.rsplit('/').next()` (which stripped `data/apps/<package>/` down to `<file>` and could not address a package helper `<package>/<helper>`), `shell::net::grant` passes `mind::network::program_identity(path)` (`"<package>/<helper>"` lowercased for `data/apps/<package>/[<version>/]<helper>[.elf]`, and `"<stem>"` lowercased for boot-disk programs) to `netpolicy::prepare`.
- No other file in `shell/` is touched.
