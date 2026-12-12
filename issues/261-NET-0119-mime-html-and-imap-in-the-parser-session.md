# 261-NET-0119 — MIME, HTML reduction and IMAP responses in the parser session (`parse.wit`'s next minor version)

**Type:** `parse`, IDL · **Owner:** `NET` · **Priority:** P2 · **Status:** open (2026-12-12) · **Blocked by:** — · **Roadmap:** [261](261-mail-client.md), [255](255-text-web-browser.md) · **Constitution:** MC-11.3, MC-11.11, MC-12.4

**Asked by:** COM, 2026-12-12, for 261-COM-0005 and 255 · **Recorded:** 2026-12-12, numbered by the kernel session from `issues/requests-NET.md`

## Problem

- `mail` parses untrusted MIME, HTML and IMAP responses in its own process, through `libmind::mime`, `html` and `mail`.
- `www` parses untrusted HTML the same way.
- `tgtxt` and `msg` already parse their untrusted input in a `parse` session that holds no authority (MC-11.11).

## Plan

1. **New calls in `parse.wit`'s next minor version,** each bounded in input and output:
   - a MIME structure with its decoded parts;
   - HTML reduced to text and links;
   - one IMAP response parsed.

   `parse/` implements them over the existing `libmind` code.
2. **The clients move to the session.** `mail` and `www` call the session and no longer parse in their own process. That change is COM's, in its own tasks.
3. **Fuzzing.** The fuzz targets for the new calls go to ASR's fuzzing, as `parse`'s existing calls do.

## Acceptance criteria

- [ ] `mind_idl.py --check` passes, and the generated files are committed.
- [ ] Host tests cover each call's bounds and a malformed input, and the `parse` suite in QEMU passes.

## Related

- 253-COM-0007, 950-COM-0003: the clients already in the session.
