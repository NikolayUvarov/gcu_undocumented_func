# Reading plain texts: encodings, broken lines, words broken at a line's end

What [266-APP-0274](../issues-done/266-APP-0274-read-shows-plain-texts-by-pages.done) learned while writing `read` (`read/src/charset.rs`, `text.rs`, `hyphen.rs`, `layout.rs`). All figures were measured on the host on 2026-12-24 with the code of that task.

## Telling the encoding

- **The order that works:** a mark (BOM); zeros at every other byte (UTF-16 without a mark, told by its spaces and line ends); UTF-8 with at most one broken sequence in ten; else the code page whose letters look most like Russian.
- **How a page is chosen.** Each letter counts by how often it is met in Russian, a capital inside a word counts against the page, and so does any character that is neither a letter nor common punctuation. The 256 KiB from the first byte above 0x7F on are looked at.
- **Capitals must count less than small letters.** Windows-1251 and KOI8-R hold the same bytes for letters, with the cases swapped: a text in capitals alone read by the other page is small letters. When both counted alike, "ГЛАВА ПЕРВАЯ. НАЧАЛО ПУТИ…" in one was taken for the other.
- **How short a text may be.** Pieces of our own Russian documents (the Constitution and the tools' guide, 287 142 characters), one starting every 97 characters, wrong of about 2300 for each length:

| Characters | Windows-1251 | KOI8-R | CP866 | the same in capitals (1251, KOI8-R, CP866) |
|---|---|---|---|---|
| 5 | 146 | 145 | 120 | 547, 614, 1 |
| 10 | 26 | 33 | 7 | 402, 470, 0 |
| 20 | 3 | 5 | 0 | 195, 281, 0 |
| 50 | 1 | 0 | 0 | 54, 87, 0 |
| 300 | 1 | 0 | 0 | 1, 0, 0 |

- **Not measured:** Ukrainian and Belarusian texts, and code pages of other languages, which `read` does not have.

## Lines a file broke at a column

Eight public domain books from [Project Gutenberg](https://www.gutenberg.org) (fetched on 2026-12-24 for measuring only; they are not in the repository): prose 1342, 1661, 2701 (English) and 30774 (Russian of the old spelling); verse 26, 228, 1041 and 16328. The column is the length that 99 lines of 100 do not pass, and a line is full when the next line's first word would not have fitted, with 6 characters to spare.

- **Prose is full:** 96 to 100 lines of 100 that go on. Without the 6 characters to spare the Russian book has 70 to 90: some of its lines stop early.
- **Whole books of verse are not:** 3 to 49 of 100.
- **Short pieces of verse look like prose.** Of parts of 60 lines, 77 of 119 of the Aeneid and 60 of 88 of Paradise Lost had more than two full lines of three, as lines of one metre are nearly of one length. Judged by that alone, a poem in a file of its own would mostly be joined.
- **Capitals tell them apart.** Lines that go on begin with a capital in 73 to 100 of 100 in 60 lines of the Aeneid, and in all of Paradise Lost and the Sonnets; in English prose in 0 to 33. `read` joins lines when more than two of three long lines are full and fewer than half begin with a capital. With that rule no part of 60 lines of those three poems is taken for prose, and all 795 parts of the three English novels are.
- **What stays wrong:** verse that begins its lines without capitals and is at least 45 characters wide may be joined; Beowulf's translation, half of it notes in prose, stays in lines as a whole. W in `read` shows any text as the file has it, and nothing joins the lines of a text the rule left alone.
- **The rule is for the whole text; each line is then judged alone.** A line that stops short ends its paragraph, so lists, headings and short verse inside prose stay in lines.

## A word parted at a line's end

The hyphen goes and the halves join, except where the word has a hyphen of its own: after из, по, во, в, кое, and before то, либо, нибудь, таки, ка. A hyphen inside other words (серо-зелёный) is lost when the file parted the word there; nothing in the text tells the two apart.

## Where a word may be broken

- **English:** TeX's patterns ([hyph-utf8](https://ctan.org/pkg/hyph-utf8), `hyph-en-us.tex`), whose notice permits any use with the notice kept. Franklin Liang's method: every pattern that matches gives digits to the places between letters, the greatest wins, and an odd one allows a break. The file's list of exceptions comes first.
- **Russian:** the patterns of the same package (`hyph-ru.tex`) are under the LaTeX Project Public License 1.2 or later, which asks that changed copies be told apart. They are not used. The rules of the spelling are few enough to write down: each part has a vowel, one letter is neither left nor carried, й, ь and ъ stay with the letter before them, ы does not begin a part, a double consonant between vowels is parted. Several places in a cluster are right then (се-стра, сес-тра, сест-ра); `read` knows the one after the first consonant and the one before the last, and takes the last that fits.
- **What the rules do not know:** where a prefix or a root begins: прог-рам-ма comes out where про-грам-ма reads better. They give a place the spelling allows, not always the best one.
- **On the screen:** a word is broken when more than an eighth of the line would be empty; the last word of a paragraph only if four characters at least go to the last line; a word with a hyphen of its own only there.
