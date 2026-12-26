# Reading plain texts: encodings, broken lines, words broken at a line's end

What [266-APP-0274](../issues-done/266-APP-0274-read-shows-plain-texts-by-pages.done) learned while writing `read` (`libmind/src/charset.rs`; `read/src/text.rs`, `hyphen.rs`, `layout.rs`), and [257-APP-0322](../issues-done/257-APP-0322-encodings-in-edit.done) while giving `edit` the encodings. The figures were measured on the host: on 2026-12-25 for the encodings, on 2026-12-24 for the rest.

## Telling the encoding

- **The order that works:** a mark (BOM); zeros at every other byte (UTF-16 without a mark, told by its spaces and line ends); UTF-8 with at most one broken sequence in ten; else the code page whose letters look most like Russian.
- **How a page is chosen.** Each letter counts by how often it is met in Russian, a capital inside a word counts against the page, and so does any character that is neither a letter nor common punctuation. The third of the same byte in a row says nothing, nor does a line of a table: without that a file of the DOS days with much of `═══` and `│` was taken for KOI8-R or Windows-1251, where those bytes are capitals. The 256 KiB from the first byte above 0x7F on are looked at.
- **Capitals must count less than small letters.** Windows-1251 and KOI8-R hold the same bytes for letters, with the cases swapped: a text in capitals alone read by the other page is small letters. When both counted alike, "ГЛАВА ПЕРВАЯ. НАЧАЛО ПУТИ…" in one was taken for the other.
- **How short a text may be.** Pieces of our own Russian documents (the Constitution and the tools' guide, 599 052 characters), one starting every 97 characters if it has two letters beyond ASCII, the wrong page of 2897 to 3758 for each length:

| Characters | Windows-1251 | KOI8-R | CP866 | the same in capitals (1251, KOI8-R, CP866) |
|---|---|---|---|---|
| 5 | 192 | 206 | 188 | 706, 802, 9 |
| 10 | 78 | 97 | 42 | 531, 693, 2 |
| 20 | 20 | 27 | 15 | 367, 480, 1 |
| 50 | 8 | 4 | 5 | 114, 183, 1 |
| 300 | 2 | 0 | 0 | 3, 1, 0 |

- **Not measured:** Ukrainian and Belarusian texts.

## Telling that there is one: a text in Russian, or something else

`read` is given a text and has to choose; an editor is given any file, and what it takes for Russian by mistake is shown as nonsense and typed into. So `charset::other` says an encoding only when it is sure (257-APP-0322):

- **What it asks.** Each byte stands for a character, none for a control sign; at least one word has two letters; at least four words in five are of Cyrillic letters alone, without a capital after a small one; and the letters beyond ASCII are worth enough: 30 on average, 42 when there are a hundred of them. A Russian or Bulgarian text gives 55, one in capitals 8 less. UTF-16 without a mark must have a blank or a line's end and seven characters in eight from the alphabets of Europe or common signs, which numbers of two bytes do not.
- **Measured on the test files of [chardet 5.2.0](https://pypi.org/project/chardet/5.2.0/)** (LGPL; fetched for measuring only, not in the repository):

| Files in | How many | Taken for |
|---|---|---|
| Windows-1251 (Russian and Bulgarian), KOI8-R, CP866 | 73 | what they are, all of them |
| UTF-16 with and without a mark | 6 | what they are, all of them |
| Mac Cyrillic | 17 | Windows-1251: 16. The small letters but `я` are the same bytes there |
| EUC-JP | 29 | CP866: 1 |
| Windows-1255 (Hebrew) | 23 | Windows-1251: 1 |
| 21 others: CP855 and ISO 8859-5 (Cyrillic too), Greek, Turkish, Thai, Arabic, Chinese, Korean, Shift-JIS, the Western and Central European ones | 244 | nothing: their bytes are shown |

- **Before the bound on the letters' worth** (only more for than against) all 29 of EUC-JP, all 23 of Hebrew and all 18 of CP855 were taken for a Russian page: their bytes are read as letters too, only not as often as Russian has them.
- **A line is not enough.** Of single lines 2865 of 2899 in the three pages are still known and two are taken for another page, but so are 1008 of 1192 lines in Hebrew, and 100 of 237 in Greek: in a line the letters' worth varies too much. A file of a line or two in such a language is shown wrongly until its encoding is chosen by hand.
- **A mistake loses nothing.** Each byte of a page has a character of its own, so a file read in the wrong one is saved with the bytes it had. In Windows-1251 one byte, 0x98, has none; it is read as the control sign U+0098, as browsers do.
- **Windows-1252 is only for those who name it** ([258-APP-0353](../issues-done/258-APP-0353-web-pages-opened.done)): a web page does, and a person can. The guess goes by Russian letters, and that page has none. Five of its bytes (0x81, 0x8D, 0x8F, 0x90, 0x9D) are control signs in the same way.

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
