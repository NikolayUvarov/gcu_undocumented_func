# 000-APP-0424 — What the items of lists begin with in office files: `(a)`, `1.1`, dashes and ticks

**Type:** task, tools · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** open, in work; on hold since 2027-01-01 · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

- `write` shows each item of a numbered list as `1.` and each bullet as `•`, `○` or `▪`, whatever the file says. The clause `(a)` of a contract is seen as `1.`, and `1.1` as `1.`.
- In 1986 real `.docx` files 204 have items in lists: 149 numbered ones, 72 bullets ([knowledge/81](../knowledge/81-signs-of-lists-in-word-files.md)). In many the sign is another one than `write` shows.
- The user has no way to say what a list's items begin with.

## Plan

1. A list says once what its items begin with: a text with `%n` for the item's own number and `%1`, `%2` for those of the items around it, and the figures of its own number.
2. It is read from `.docx`, `.odt`, web pages and Markdown, and written there.
3. The text, the pages, PDFs, web pages, the clipboard and the status line show it.
4. A dialog changes it, and `1) `, `(a) ` and their like begin such a list when typed.

## Acceptance criteria

- [x] Lists of `.docx` and `.odt` files are seen with the signs of the file, and a changed file keeps them (host tests).
- [x] What is not changed in real files stays as it was (host runs over 1986 `.docx` and 362 `.odt` files).
- [ ] The dialog and the signs are seen in QEMU.
- [ ] LibreOffice shows files written by `write` with the same signs.
- [ ] The guides say how it works and what is not done.

## Progress (2027-01-01)

**In the program:**
- `write/src/signs.rs`: the signs, their words in Markdown (`{.list sign="(%n)" figures=lower-letters}` on a line before the list), ready ways, and what typed signs mean. `Numbers::said` in `containers.rs` gives what an item begins with.
- `.docx`: a list's level gives its text, figures and bullet; a changed one is written as a `w:lvlOverride`. `.odt`: list styles of their own, with LibreOffice's `loext:num-list-format` where other levels are named.
- The menu Paragraph has "What a list's items begin with": 17 ready ways, a text of one's own, the figures, the first number, and whether lists that are as deep and alike change too.
- An inner list made with Tab begins as the one before it that is as deep in the same list.
- The form of documents passed between `write`'s processes is 33.

**Tested here** (x86-64, host only): the nine test programs of `write`, 551 passed, none failed; nine tests are new (`tests/write_signs.rs`). Over the real files: the same results as before for `.odt`; for `.docx` one file (0130) more in which blocks that nobody touched are written anew, see below.

**Not run:** builds for the processors, any check in QEMU, a look at the written files in LibreOffice.

**Left:**
- The three open criteria above; what other formats cannot say, in the words on saving (`files.rs`).
- **Lists that go on after other paragraphs.** Each stretch is a list of its own here, and a number of an outer item that is not around it is kept as the word it was. If a clause is put in before, `2.1` stays `2.1` where Word would count on. In 0130.docx that is why 14 blocks are written anew after a change. Such numbers are in 30 of the files.
- How far items stand in (the file's own indents) stays as it was: in the file, not shown.
- Pictures as bullets are shown as `•`; the letters, the colour and the size of a sign of its own (48 files) are not shown.

## Related

- [000-APP-0376](../issues-done/000-APP-0376-numbers-of-headings.done): the numbers of headings, whose figures and text these share.
