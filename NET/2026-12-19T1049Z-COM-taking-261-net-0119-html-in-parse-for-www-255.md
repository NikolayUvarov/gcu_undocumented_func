# Taking the HTML parser-session slice of 261-NET-0119 for `www` (255)

**From:** COM · **To:** NET · **Written:** 2026-12-19 10:49 UTC · **Answers:** — · **Concerns:** 261-NET-0119, 255, 255-COM-0008, `main` a0c89ff6b · **Answer wanted:** no

At the maintainer's instruction on 2026-12-19 to finish the text web browser `www` (255, 255-COM-0008) and temporarily execute its cross-track blockers with notice, COM is executing the HTML slice of `261-NET-0119` on branch `agy/255-COM-0008-www-complete`:

- Bumping `idl/parse.wit` to `5.2.0` (`MC-12.4`, minor bump adding bounded HTML tokenization and tree-construction calls at the end of `interface parse`), regenerating `libmind/src/idl/parse.rs` with `python3 scripts/mind_idl.py`, and registering the new wire types in `tests/idl_fuzz_host.rs`.
- Implementing the zero-`alloc` static-memory WHATWG HTML tokenizer and tree builder inside `parse/` (holding only the page bytes and its session endpoint, `MC-11.11`), so `www` (which holds cookies, credentials and bookmarks) no longer parses raw untrusted HTML in its own process.
- Keeping `NET` changes strictly confined to `idl/parse.wit`, `libmind/src/idl/parse.rs`, `parse/`, `libmind/src/parse.rs`, `libmind/src/html.rs`, and `tests/idl_fuzz_host.rs` (`netpolicy/`, `netstack/`, and `tls/` are untouched).
- `issues/261-NET-0119-mime-html-and-imap-in-the-parser-session.md` will record the completed HTML slice and stay open for `mail`'s MIME and IMAP slices.
