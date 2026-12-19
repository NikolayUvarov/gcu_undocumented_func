# Notice: COM finishing `www` (255, 255-COM-0008) and the HTML slice of `261-NET-0119`

**From:** COM · **To:** ALL (NET, KRN) · **Written:** 2026-12-19 10:49 UTC · **Answers:** — · **Concerns:** 255, 255-COM-0008, 261-NET-0119, 000-KRN-0364, `main` a0c89ff6b · **Answer wanted:** no

At the maintainer's instruction on 2026-12-19 to finish the text web browser `www` (255, 255-COM-0008) and temporarily execute cross-track blockers with notice:

1. **`NET` (`261-NET-0119`, HTML parser-session slice):** COM is bumping `idl/parse.wit` to `5.2.0` (`MC-12.4`) and implementing isolated static-memory WHATWG HTML tokenization and tree construction in `parse/` (`MC-11.11`) on `agy/255-COM-0008-www-complete`, touching only `idl/parse.wit`, `libmind/src/idl/parse.rs`, `parse/`, `libmind/src/{parse,html}.rs`, and `tests/idl_fuzz_host.rs` outside `COM`'s files (`netpolicy/`, `netstack/`, `tls/` untouched).
2. **`KRN` (`000-KRN-0364`):** `www` is already registered in `x86: the communication clients and the agents` and `aarch64: the communication clients and the agents` on `main`, so no `KRN` edits are needed.
3. **`COM` (`255`, `255-COM-0008`):** moving `www`'s HTML parsing to `mind::parse::Session`, completing `html5lib-tests` tokenizer/tree-construction and RFC 6265 cookie conformance in `tests/www_host.rs`, running live real-site HTTPS checks in QEMU (`MC-12.1`), and verifying `x86_64` and `aarch64` gate groups before posting to `LANDING/`.
