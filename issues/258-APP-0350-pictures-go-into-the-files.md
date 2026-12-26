# 258-APP-0350 — `write`: the pictures of a document go into its `.odt` and `.docx` files

**Type:** task, tools · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-11.5, MC-12.1

Part of [258](258-wysiwyg-document-editor.md); found missing while its plan was compared with what is there (2026-12-26).

## Problem

A picture beside a document is written into an `.odt` or `.docx` file as the address of that file. The file sent to somebody else has no pictures. Three more things go wrong with it:

- LibreOffice 24.2.7 shows a frame of an `.odt` file that says no size as a square of 0.22 inches, and `write` says none.
- Pictures that are inside an `.odt` file are lost when it is saved as `.docx`, and the other way round.
- A web page made of such a file shows none of its pictures.

## Plan

- What a document shows from beside its file goes into the file when it is saved as `.odt` or `.docx`: once, however often it is shown, and known by its first bytes and not by its name.
- Pictures inside a file go along when it is saved as the other kind.
- A photo that says its camera was held sideways is turned for good: other programs do not look at that in a document.
- The document goes on having them, whether the files beside it are still there or not, and what was not saved finds them after a crash.
- A web page has the pictures that were inside a file in itself.

## Acceptance criteria

- [x] LibreOffice shows the pictures of a document saved as `.odt` and as `.docx`, in their proportions, with no other file at hand.
- [x] `.odt` saved as `.docx` and `.docx` saved as `.odt` keep their pictures.
- [x] What nobody changed in a file stays as it was, links to pictures among it.
- [x] A `.docx` file with pictures is valid by its schemas, and the parts of both kinds are declared.
- [x] Host tests.
- [ ] A check in QEMU.

## Resolution

- **`write/src/pictures.rs`** says what a picture is by its first bytes, how large it is (PNG, JPEG, GIF, BMP, TIFF, WebP, WMF, EMF, SVG), which ones go into a file, under what names, and turns photos. `odt/writing.rs`, `docx/writing.rs` and their `package.rs` put them there and declare them.
- **Nobody's links are touched:** a picture that the file led to before stays a link; only what is new in the document, or what comes from another kind of file, goes in.
- **The document has them from then on** (`Album`, 64 MiB at most): the second save takes the same bytes, and what was not saved is kept with the names in the file.
- **A frame of an `.odt` file says its size** in inches, a share of the text's width among it: of the file's own page if it has one.
- **A web page** made of a file with pictures has them as `data:` addresses.
- **The line below the page says** how many pictures went into the file and how many stay beside it.
- What is in the files is in [odt.md](../docs/write/odt.md), section 3, and [docx.md](../docs/write/docx.md); what LibreOffice does with them in [knowledge/58](../knowledge/58-opendocument-texts-changed-in-place.md) and [59](../knowledge/59-docx-files-changed-in-place.md).

**Tested here** (2026-12-26, x86-64):
- **On the host:** `tests/write_screen_host.rs` has nine tests more (`tests/write_pictured.rs`): names, kinds and sizes, both kinds of files, one into the other and back, own links, bounds, declarations, photos held in all eight ways compared dot by dot, web pages, and 6000 random documents taken from `.odt` to `.docx` to `.odt` with every picture byte for byte. All tests of `write_odt_host`, `write_docx_host`, `write_host`, `write_changes_host`, `write_comments_host`, `write_pdf_host` and `write_desk_host` pass.
- **LibreOffice 24.2.7:** a document with a PNG, two JPEGs, one of them held sideways, a GIF, a BMP, a TIFF, a WebP and an SVG, in words, a cell and a note: shown as meant in both kinds of files, but for the last two in `.docx`, which stay links.
- **Real files:** 153 `.docx` and 8 `.odt` files that show 427 pictures of their own were saved as the other kind. 3 pictures are of kinds that cannot go over, which is told; the others are there byte for byte. LibreOffice shows all PNGs, JPEGs, GIFs and TIFFs of all 161 files, none of them out of proportion.
- **The schemas** of ECMA-376 for the 8 `.docx` files made so and the document above.
- **Built** for x86-64 and AArch64.

**Not run:** the check in QEMU (`write_docx_check` looks for the pictures now); the whole suites with this commit; our files in Word or OpenOffice; a real machine.

**Known limits:**
- A picture of an `.odt` or `.docx` file is shown as large as its dots say, not as the file says, and goes over to the other kind so.
- An SVG or WebP stays beside a `.docx` file: Word wants another picture for it, which `write` does not make.
- A text saved as Markdown has the pictures that were inside a file no more, which is told before.
- What is copied from one document into another brings a picture's address only, as before: a picture inside the first file is not found in the second one, or another one of that name is.

## Related

- [258](258-wysiwyg-document-editor.md), [258-APP-0341](../issues-done/258-APP-0341-opendocument-texts-both-ways.done), [258-APP-0342](../issues-done/258-APP-0342-word-texts-both-ways.done)
