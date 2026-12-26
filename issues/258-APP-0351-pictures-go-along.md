# 258-APP-0351 — `write`: pictures go along into another document and out of a file

**Type:** defect, tools · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-11.5

Part of [258](258-wysiwyg-document-editor.md); found while [258-APP-0350](258-APP-0350-pictures-go-into-the-files.md) was written.

## Problem

- **A copied picture may become another one.** What is copied in one document and put into another one brought a picture's address only. Word and LibreOffice give names like `word/media/image1.png`, so in the second document that address was another picture, or none, and the file saved from it had the wrong one.
- **Pictures beside a text got lost the same way** if the second document was in another directory. So did those of a Markdown text saved in another directory.
- **A document saved as Markdown lost the pictures inside its file.** That was told before, but there was no way to have them.

## Plan

- What was copied takes the bytes of the pictures that only its document has when another document is opened, and the second document gives them an address of their own.
- Addresses of files beside a document are led anew from the other directory.
- A Markdown text gets such pictures as files in a directory beside it. Files that are there already are left as they are.

## Acceptance criteria

- [x] A copied picture is the same one in each kind of document, whatever pictures that has, also after a save and read again.
- [x] A document with pictures inside its file, saved as Markdown and opened again, shows them.
- [x] Files that were beside the text before are not written over.
- [x] Host tests.
- [ ] A check in QEMU.

## Resolution

- **A copy** (`carried` in `write/src/pictures.rs`): when another document is opened, what was copied gets the bytes of the pictures that only its own document has, 64 MiB at most. Addresses of files and links beside it lead there from the other directory.
- **Put in** (`receives`): such a picture gets an address that neither the file nor the document has, or the one it got before. From then on it is saved, drawn and counted like others.
- **A Markdown text** (`Pictures::beside`): each picture that only the document has is written to `NAME-pictures/` before the text. If a file of that name is there, the same picture is used as it is, and another one stays: the new one gets the next number. The line below the page says how many were written, and where.
- **A Markdown text saved in another directory**, and a web page made there, lead to the pictures from there.
- **Told before the save:** pictures that cannot be put there, as they are of no known kind or beyond 64 MiB in all.
- **A WMF picture without the outer head**, which Word's files have too, is known as one: it was told of as lost before.
- What is written where is in [odt.md](../docs/write/odt.md), section 3.

**Tested here** (2026-12-26, x86-64):
- **On the host:** `tests/write_pictured.rs` has three tests more. In one, what is copied from each of the three kinds of files goes into each, where another picture has the same name, and is saved in all three kinds and read again. The others are of the files beside a text (written once, not over another one, not after a save that was given up) and of the ways from one directory into another. All tests of `write_odt_host`, `write_docx_host`, `write_host`, `write_changes_host`, `write_comments_host`, `write_pdf_host`, `write_desk_host` and `write_screen_host` pass.
- **Real files:** 153 `.docx` and 8 `.odt` files that show 427 pictures of their own were made into Markdown. 425 were there byte for byte and in the same order; the other two lead to parts that are no pictures, which is told. pandoc 3.1.3 finds a file for each of the 425.
- **Built** for x86-64 and AArch64.

**Not run:** the check in QEMU (`write_docx_check` has the pictures beside a Markdown text now); the whole suites with this commit; a real machine.

**Known limits:**
- A picture that came from another document and was not saved before a crash is missing in what is kept of the text: its words stay.
- Links, and pictures that stay beside an `.odt` or `.docx` file, are not led anew when the document itself is saved in another directory.
- Beyond 64 MiB of pictures in one copy, the others bring their words only.

## Related

- [258](258-wysiwyg-document-editor.md), [258-APP-0350](258-APP-0350-pictures-go-into-the-files.md)
