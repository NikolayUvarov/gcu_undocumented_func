# Markdown read, changed and written back without losing anything

What [258-APP-0338](../issues-done/258-APP-0338-a-document-and-its-file.done) learned while writing the model of the document editor `write` (`write/src`). The format itself: [docs/write/format.md](../docs/write/format.md). Measured on 2026-12-25 in a container on x86-64, one core, `rustc -O`, beside other work.

**Sources:** [CommonMark 0.31.2](https://spec.commonmark.org/0.31.2/) (2024-01-28) and its 652 examples (`spec.json`, SHA-256 `d431b29d…b2a20`), the [GitHub Flavored Markdown spec](https://github.github.com/gfm/) for tables, ticked items and struck words. The specification is under CC BY-SA 4.0: its examples are not in the repository, and the test that reads them is given the file's name (`MIND_COMMONMARK`).

## Reading, compared

- **The examples:** 652 of 652 give the specification's page. All are written back byte for byte when nothing was changed. Written anew as a whole, all are read again as the same document.
- **2107 texts of this repository against pandoc 3.1.3** (`-f commonmark+pipe_tables+strikeout+task_lists+footnotes`), as characters with their looks and the tags around them: 2078 the same. The others:

| Files | pandoc | `write` |
|---|---|---|
| 13 | makes two lists of ticked items and others standing together, or keeps `[x]` as text in a numbered or mixed list | one list, and the box in any of its items, as GitHub's specification has it |
| 11 | puts the paragraphs of a list of ticked items apart when two empty lines follow it, and together when a paragraph stands apart in one item | the specification's rule: an empty line between two items, or between two blocks of one |
| 3 | needs an empty line before a table | the line before a table's row of dashes is its head, whatever stands above |
| 2 | takes the first lines between `---` for a rule and a heading, as the specification says | the file's own data, not shown |

- **It is quick:** 10 MB in 0.2 s, 35 ns a byte at most among those files. Writing 10 MB anew and reading it again to compare: 2.3 s more.

## Writing back is the hard part

The specification says how a text is read, and nothing of how to write one that is read as wanted. Random documents (300 000) and random texts (300 000), each written, read again and compared, found all of what is below. None of it is in the specification's examples.

- **Signs of emphasis are not brackets.** `**` opens or closes by the letters around it: `**"a"**b` is not strong, and `*a**b***` may be read in two ways. No way of writing is right for all. Trying a few in turn and reading each again is short and sure; the last resort is the letter beside a sign written by its number (`&#98;`), as the end of a `;` counts as a sign.
- **A backslash takes the number of the letter after it apart:** `\&#97;` reads as `&#97;`, as plain letters, since `\&` is a plain `&`. The backslash has to be doubled.
- **Lists run together.** Two lists beside each other become one unless their signs differ (`-` and `*`), and an item that begins with a block of code or an empty line needs its text on a line of its own.
- **`- - -` is a rule:** three empty lists in one another have to be written on three lines.
- **Looseness belongs to the list,** not to an item: one empty line in an item sets all of its paragraphs apart. A model that keeps it by item has to even it out before comparing.
- **A definition can be made by accident:** `[a]: b` at a paragraph's start is one, and so is a text that ends with `]` before a `:` of the next run. A definition that no block uses is still the author's and has to be kept, once.
- **A tag may turn its line into a block of HTML,** and then the emphasis in it is text. Three spaces before it do not help. A space written by its number does (`&#32;<b>`).
- **A `|` in a table's cell** ends it even inside of code, and `\|` is the way to say it. So a code that is `\|` itself cannot be said: `write` takes such a table for one that needs its own signs.
- **HTML that is not ended** (`<!--` with no `-->`) runs to the end of its container. When the block is moved, it takes in what follows.

## Comments: Pandoc's signs

Pandoc 3.1.3 with `--track-changes=all`, both ways between Markdown and `.docx` (2026-12-26, [258-APP-0346](../issues-done/258-APP-0346-comments-in-write.done)):

- **The signs** are `[what is said]{.comment-start id="1" author="Ann" date="2026-12-26T10:00:00Z"}` and `[]{.comment-end id="1"}`. They may stand inside of strong words, headings and tables.
- **In the braces** `"` and `\` have a backslash before them, entities are decoded, and a line end within quotes is a space.
- **Attributes it does not know,** such as our `parent` and `.done`, are read but do not reach the `.docx` file. It knows no answers.
- **A comment of several paragraphs** is written with `\` and a line end. A `<br>` in a table's cell is lost on the way to `.docx`.
- **Bounds of our own:** a file with 1.28 MB of marks that never end, or that all overlap, is read in 16 to 227 ms on the host and saved in 0.5 to 6.4 s.

## Recorded changes: Pandoc's signs

Pandoc 3.1.3 with `--track-changes=all` (2026-12-26, [258-APP-0347](../issues-done/258-APP-0347-tracked-changes-in-write.done)):

- **The signs** are `[words]{.insertion author="…" date="…"}`, `[words]{.deletion …}`, and at a paragraph's end `[]{.paragraph-insertion …}` or `[]{.paragraph-deletion …}`.
- **Both ways:** the marks of words go into a `.docx` file and come back. Those of paragraphs' ends are read from one, and left out when one is made from Markdown.
- **Words put in and taken out again** come from a `.docx` file as put in only: Pandoc does not look at a `w:del` within a `w:ins`.
- **There is no sign for "changes are recorded from now on".** `write` says it with a word of its own beside its format's version ([258-APP-0348](../issues-done/258-APP-0348-changes-recorded-while-editing.done)); Pandoc keeps that line as metadata.
- **Two signs on one stretch** are written one within the other, `[[words]{.deletion …}]{.insertion …}`.

## Time

- **Naive reading is quadratic** in many places: rows of `[`, of backticks of different lengths, `<` without `>`, `*a **a *a …`, thousands of definitions of one name, nested `<b>`. Each needs its own bound: the last place looked for in vain is remembered, the openers that cannot match are dropped, the names are sorted.
- **How they were found:** 59 kinds of repeated texts timed at 20 000 and 80 000 bytes. The longest of the larger took 0.4 s (a table of 256 columns and short rows), the rest under 0.1 s.
- **Comparing one paragraph at a time must not take the whole document along.** Each paragraph's check had a copy of all the links of the document: 10 MB took 387 s, and 2.5 s once the paragraph's own links alone were taken. The hostile texts had missed it, as none had many paragraphs with both emphasis and links.
