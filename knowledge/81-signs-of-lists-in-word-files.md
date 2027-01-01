# What the items of lists begin with in Word files

Learned while `write` came to show it ([000-APP-0424](../issues/000-APP-0424-signs-of-lists-items.md), 2027-01-01). The files are 1986 `.docx` files of other programs' tests and of public repositories, named here by their numbers in the working set; they are not in this repository. Counted by scripts over `word/document.xml`, `word/styles.xml` and `word/numbering.xml`; headings with numbers are left out. What the elements mean is in ECMA-376-1, 17.9 (numbering) and 17.18.59 (number formats).

## What the files have

204 files have items in lists, 2096 paragraphs in all: 149 files numbered ones, 72 bullets.

| Numbers, by form and text | Files | Paragraphs |
|---|---|---|
| decimal, `%n.` | 79 | 707 |
| decimal, `%n` | 14 | 53 |
| `%1.%n` | 11 | 46 |
| lowerLetter, `%n.` | 9 | 57 |
| none, without a text | 8 | 14 |
| upperLetter, `%n.` | 6 | 23 |
| `%1.%n.` | 6 | 14 |
| `%1.%2.%n` | 6 | 14 |
| `%1.%2.%n.` | 5 | 11 |
| `%n)` | 4 | 10 |
| lowerRoman, `%n.` | 3 | 21 |

Here `%n` stands for the number of the item's own level, which the files write as `%1` to `%9`. Others are in three files or fewer.

| Bullets, by character and font | Files | Paragraphs |
|---|---|---|
| U+F0B7, Symbol (a dot) | 42 | 457 |
| `o`, Courier New (a ring) | 7 | |
| U+F0A7, Wingdings (a square) | 6 | |
| a picture | 6 | |

- **Upper levels** are named by 169 paragraphs in 30 files, and 40 paragraphs in 30 files leave a level out.
- **Letters of its own** (bold, colour, size) has the sign of 260 paragraphs in 48 files.
- **Behind the sign** stands a tab in 1951 paragraphs, nothing in 101, a space in 44.
- **Indents** of the first level are 720 twips with the sign 360 before it in 92 files (688 paragraphs); 56 files (655 paragraphs) say indents of their own at the paragraphs.

## Signs in fonts of small pictures

- Such a font has its signs at U+F000 to U+F0FF or at the same places without the F000. `write` turns them into the characters that look so: U+F0B7 of Symbol is `•`, U+F0A7 of Wingdings `▪`, U+F0FC `✓`.
- LibreOffice 24.2.7 writes the dash `–` of a list into a `.docx` file as the minus of Symbol (`tests/data/write/libreoffice.docx`). `write` takes it for a dash.
