# DOC files (Word 97 to 2003): what of the format a reader of text needs, and how its files are

What [266-APP-0280](../issues-done/266-APP-0280-read-shows-doc-documents.done) learned while writing DOC for `read` (`read/src/compound.rs`, `doc.rs`). Figures were measured on the host on 2026-12-24 with the code of that task.

## Sources

- **The format:** Microsoft's Open Specifications, read and not taken into the repository; only facts of theirs are here.
  - [MS-DOC](https://learn.microsoft.com/en-us/openspecs/office_file_formats/ms-doc/), the document. PDF with SHA-256 `23fd1a8413ff8fa2902097060ae7dea031fca9a7979ca20633c141a756ddb27c`.
  - [MS-CFB](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cfb/), the compound file. `dc5c9924fb9b1eaf074e319511fb99121c22124e868461f1de95849fdd3d6919`.
  - [MS-ODRAW](https://learn.microsoft.com/en-us/openspecs/office_file_formats/ms-odraw/), drawings and pictures. `fbc67309646b0b95e87f66eb7a3d89c6f08153c46379f496b886a8deae42d7e5`.
  - [MS-OSHARED](https://learn.microsoft.com/en-us/openspecs/office_file_formats/ms-oshared/), what is shared, as the forms of numbers. `fb371245d7a6e217c2c02bf9d0736f7282fafe9242fb8fc96d009294beed2725`.
- **The files:** all 338 files `.doc` and `.dot` in the `qa` directories of LibreOffice 24.2.7.2, whose archive [46](46-docx-files.md) names. Fetched for measuring only.
- **What they were compared with:** the text that LibreOffice 24.2.7.2 itself writes of them, as in [46](46-docx-files.md).

## The file

- **A compound file is a small file system:** sectors of 512 bytes (or 4096), a table that says which sector comes after which, a directory that is a tree, and streams. Streams under 4096 bytes are in sectors of 64 bytes within another stream.
- **Streams that matter:** `WordDocument` (the first block, the text, and pages of 512 bytes that say how it is shown), `0Table` or `1Table` (which of them, a bit of the first block says), `Data` (pictures, fields of forms, long properties), `\5SummaryInformation` (the title and the author). `Macros` and `ObjectPool` are storages.
- **An encrypted DOCX is a compound file too,** with a stream `EncryptedPackage`. One made by Word 2007 (`Encrypted_MSO2007_abc.docx`) also has a `WordDocument` of 4096 zeros, so `EncryptedPackage` has to be looked for first.
- **The first block** begins with `EC A5`. Word 6 and 95 write `DC A5`, in a compound file or as the file itself; Word 2 `DB A5`, Word 1 `9B A5`. These are other formats.

## The text

- **It is in pieces.** A table (in the part called Clx) lists them in the order they are read in, each with its place in the stream and whether its characters have one byte (Windows-1252) or two (UTF-16). They need not follow one another in the file.
- **Seven texts are one after another in it:** the document, the footnotes, the headers and footers, one of no use, the comments, the endnotes and the text boxes. The first block has the length of each.
- **How it is shown is said of places in the file, not of places in the text:** two lists of pages, one for characters and one for paragraphs. Each page is found by the place, and has at most a few dozen entries.
- **What is said is a list of properties:** two bytes of a name, whose top three bits give the length of the value, and the value. A program passes over a name it does not know.
- **A paragraph's own are at its end mark,** and so is the number of its style. A character's are those of the paragraph's style, then of the characters' style, then its own. Of a switch, 0x80 means "as the style has it" and 0x81 "the opposite".
- **Properties too long for a page** are in the stream `Data`, and a property has their place.
- **Marks among the characters:** 13 ends a paragraph, 7 a cell or a row, 12 a page or a section (the end of a section only where the list of sections says so), 11 a line; 19, 20 and 21 are the parts of a field; 1 is a picture in the text, 2 a note's number, 5 a comment, 8 a drawing beside the text, 40 a character of a symbol font, each only with a property that says it is special.

### Styles

- **Built-in styles have numbers that are the same in every language,** and names that are not: 1 to 9 are the headings, 19 to 27 the lines of contents, 62 the title, 74 the subtitle, 84 the block text. Checked against the names the files give (`Heading 1`, `Título 1`, `Titre 1`, `標題 2`, …): none has a style of another kind under one of these numbers, and one has a blank name there.
- **A style says only what differs from the one it is based on.** The whole of it is found by going down to the first one and back.

### Lists

A paragraph has the number of a list and a depth. The list names a scheme, and the scheme has nine levels, or one. This is the model of DOCX ([46](46-docx-files.md)), and `read` counts both with the same code. What differs:

- a level's text has the characters 0 to 8 where the numbers of levels stand, and a list of their places;
- the levels come after the list of schemes and outside of its stated length;
- list 0, or 0xF801, means none.

### Tables

There is no table in the file. A paragraph says that it is in one, and how many tables deep. A cell ends with the character 7; in a table within a table, with an ordinary end of a paragraph that has a property. A row ends with one more mark, of a paragraph with a property of its own.

### Sections

How a section begins is a property of the section that begins: on the next page, or where the one before ended. MS-DOC says of its property that it is how the break *terminates* the section, but ECMA-376 (17.6.22) says of the same property in DOCX that it is how the section is placed after the one before, and LibreOffice reads both so. **`read` had taken it from the section that ends**, in DOCX; mended with this task. What Word does was not looked at.

### Pictures

- A picture in the text has its place in `Data`: a head of 68 bytes, then a shape's record and the picture's.
- One beside the text is a shape, found in three steps: the place of the character 8 gives the shape's number, the shape has the number of a picture, and the list of pictures has where its bytes are, in the stream `WordDocument`.
- A picture's record has the bytes of a JPEG or a PNG file as they are, after 17 or 33 bytes. EMF, WMF and PICT are packed; a bitmap has no file's head.
- A text box's text is found by the number of its shape.

## What the files gave

- **What they are:** 286 compound files, 11 of older formats that are not, one DOCX, one empty file, and 39 that LibreOffice's project keeps scrambled (files that once broke office programs, named `CVE-…` and `EDB-…`, with RC4 and the key `43 56 45`, as its tests read them).
- **Of the 286 compound files 250 are read.** 23 are of Word 6 or 95 and are refused by name, 1 has no document in it, and 12 are damaged: the block that begins a document is not there, or the table of pieces is not. LibreOffice shows characters of seven of these 12.
- **Of the 39 scrambled ones,** unscrambled for this check alone, 36 are read and 3 refused, none with a crash.
- **The words are LibreOffice's.** Of 82 030 words in its texts 755 are not in `read`'s, in 18 of the 250 files. 270 of them are deleted words, 248 are in fields that mark places for an index and a table of contents, 126 are in one damaged file (`ofz7322-1.doc`), 63 are numbers in the manner of East Asia, which are decimals in `read`, and 25 are hidden text. Of the other 23, those looked at are fields that LibreOffice works out anew, or the headers of documents that have no other text.
- **`read` has more in 74 files:** text boxes, notes, and tables beside the text, which LibreOffice's text leaves out.
- **The numbers of lists** are the same in 162 of 228 lines; of the others 64 are numbers in the manner of East Asia, one is spelled out, and one is a mark of a form.
- **How long it takes** on the host (x86-64, one core): the document with the most text (241 KB in nine chapters) opens in 10 to 16 ms, the next (118 KB) in 5 to 8 ms, each of the others in less than 2 ms.
- **Damage:** 200 000 documents made of parts as they come, half of them damaged besides, and 127 200 copies of the real ones up to 300 KB, damaged in up to eight places or cut: no crash, and none took longer than 1.5 s (with checks of overflow on). The first of these runs found one overflow, in the length of a picture that ends before it begins.

## What a file may do to its reader

- **A header may be overwritten and the rest be whole.** The size under which a stream is a small one is in the header, and the format fixes it at 4096. `ofz7322-1.doc` has another number there: a reader that takes 4096, as LibreOffice does, reads the file.
- **Chains may turn back.** A chain of sectors is followed for no more steps than there are sectors, and the tree of the directory visits each entry once.
- **Lengths may be of anything.** The first block may give a text a length of two billion characters: what there is ends where the pieces end, and `read` stops after going through 64 million characters, some of them more than once.
- **Properties elsewhere may name others elsewhere.** `read` follows four.
- **The first piece may not begin at the first character** (`hang-9.doc`): what comes before it is not there.

## Not measured

Files straight from Word or WPS that are in no test set; documents of several hundred pages; right-to-left texts; what Word itself shows where it and LibreOffice differ. The old kind of lists (`sprmPAnld`, of Word 6, kept by some files of Word 97) is not read; whether files of the set use it was not counted.
