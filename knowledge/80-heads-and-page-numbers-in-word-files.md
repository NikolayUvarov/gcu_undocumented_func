# Heads, feet and numbers of pages of the sections in Word files

Learned while `write` came to show them for each section ([000-APP-0419](../issues-done/000-APP-0419-heads-and-numbers-of-each-section.done), 2027-01-01). The files are 1986 `.docx` files of other programs' tests and of public repositories, named here by their numbers in the working set; they are not in this repository. What the elements mean is in ECMA-376-1: 17.6.12 (numbers), 17.10 (heads and feet), 17.18.77 (kinds of sections). Word itself was not at hand. What a single section says of its heads is in [59](59-docx-files-changed-in-place.md).

## What the files have

169 files have two sections or more. Of all files:

| What | Files |
|---|---|
| Heads or feet differ between the sections | 31 |
| They differ on first pages only | 6 |
| A number of pages is said to begin somewhere (`w:start`) | 91; in 13 a section after the first one says it |
| The first section begins at another number than 1 | 41 |
| Digits are said (`w:fmt`) | 268, of these `decimal` 264, `lowerRoman` 2, `upperRoman` 1, `hebrew1` 1 |
| Numbers of chapters before those of pages (`w:chapStyle`) | 3 |
| A section after the first with a first page of its own (`w:titlePg`) | 17 that begin a page, 13 `continuous` ones |
| A section that begins an even or an odd page | 5 |
| Even pages have their own (`w:evenAndOddHeaders`) | 48 |

## Where a page belongs

- **A page is of the section of its first words.** `write` takes its head, its foot and its digits from that one. Where a `continuous` section begins in the middle of a page, its own head comes on the next page.
- **A page break right before the end of a section, in the same paragraph,** leaves nothing but the paragraph's mark after it. Seven files have that (0065, 0187, 0304, 0415, 1548, 1824, 1827; in 0187 words follow the break). The next page is then that of the next section: in 0415 Word's own marks (`w:lastRenderedPageBreak`) have the next section's first words at the top of it.
- **`w:titlePg` of a `continuous` section** whose first words are the first of a page so gives that page the head of a first page (1824, page 2, which has no foot then). LibreOffice shows the number 2 there.

## Not known

- **Which number a page has on which a `continuous` section with `w:start` begins,** and which one the page after it has. The standard says "the page number that appears on the first page of the section" and no more, and no source was found for what Word does. `write` counts the page that the section begins on as its first one, so the next page is its second. Three files have such a section (0415, 1421, 1518). What Word saved in them does not decide it: 0415 and 1421 have numbers of chapters as well, the number saved in a foot does not say which page it was on, and 1518 has no feet.
- **A section that begins an even or an odd page** has the next page "blank if necessary" (17.18.77). `write` gives the number and makes no blank page.

## How near one comes

Words in the upper and the lower tenth of each page, in the PDF file of `write` and in that of LibreOffice 24.2.7.2, for the 169 files:

| | Files with the same words on all pages |
|---|---|
| `write` with the head of one section on all pages | 97 |
| `write` with those of each section | 104 |

- **The same now:** 0111, 0142, 0160, 0196, 0688, 1007, 1186, 1886. No longer: 1824, as above.
- **What is left has other reasons** where it was looked at: fields `STYLEREF` in heads, which `write` keeps with the words they have (0415, 0839, 1841); dates; another number of pages; a foot that stands a little higher, with the right numbers in it (0874, 1562).
- **The number of pages did not change:** 113 of 141 files have as many as Word wrote into them, as in [79](79-columns-in-word-files.md).

## `.odt` files

None of 362 `.odt` files has text on kinds of pages with heads that differ beyond the first page, and one begins its numbers anew. So nothing was done for them.
