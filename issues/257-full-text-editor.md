# 257 — The text editor, full-featured: `edit` grown into a programmer's and writer's editor

**Type:** main task, tools · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** track G (user services: the editor) · **Constitution:** MC-3.1, MC-5.1, MC-11.3, MC-12.1, MC-12.3

**Recorded by:** the tools track, 2026-10-23, at the maintainer's request: a text editor in two variants, a text one and a WYSIWYG one ([258](258-wysiwyg-document-editor.md)). This is the text one.

## Problem

`edit` (issue 067, `docs/tools/README.md` section 4.2) is a panel text editor in the mcedit and FAR style. It has:

- a piece table with a line index, files up to 8 MiB;
- UTF-8 with line endings kept;
- search, replace and go to line, undo and redo;
- selection with Shift and the editor's own clipboard;
- syntax colours for ten languages, the mouse, read-only mode.

What a full editor has and `edit` has not:

- **More than one file:** buffers, tabs, a split view.
- **Search:** regular expressions, across files, case and whole-word options, search history.
- **Editing:**
  - column (block) selection; multiple cursors;
  - indentation of a selection, comment toggling;
  - matching brackets, auto-indent;
  - sorting and joining lines, case conversion;
  - macros (record and replay).
- **Large files** past 8 MiB, read by window as `view` does.
- **Its hex mode,** a deviation of issue 067 (only `view` has one).
- **A system clipboard** shared with the shell, `fm` and other programs.
- **Files:** recent files, sessions (the open files and positions kept), backups and recovery after a crash, a file changed outside the editor noticed.
- **Line endings and encodings** converted on request; a BOM kept or dropped.
- **Settings** in a file (`data/apps/edit/edit.conf`): tab width, spaces or tabs, wrap, colours, key bindings.
- **For programmers:**
  - an outline of a file's functions or headings;
  - a jump to a line from `grep -n`'s or a compiler's output;
  - spell checking for Russian and English.

## Plan

- **Keep `edit`'s keys and screen;** add, don't change. The F-key bar and the menu grow as the features do, each documented.
- **The core** stays a `no_std` module tested on the host (`tests/edit_host.rs`). Each feature's logic is host-tested before its screen.
- **In order:**
  1. buffers and a split view; regular-expression search (a `no_std` engine, for example `regex-automata` without `std`, recorded in THIRD_PARTY.md) and replace, search across a directory through the program's VFS scope;
  2. column selection, indentation of a selection, comments, brackets, auto-indent, line operations, multiple cursors;
  3. large files by window; the hex mode;
  4. sessions, backups and recovery (records of the changed texts in the editor's own directory), external changes noticed by the file's size and time;
  5. the system clipboard (a request to `KRN`: a clipboard service with a capability per program, text only, the user's paste explicit);
  6. settings and key bindings; macros;
  7. the outline and jumps; spell checking.
- **Budgets:** the editor's memory is its own quota (MC-5.1); a file too large for it opens by window, never fails silently.

## Progress

- **Step 1, buffers and a split view:** done in [257-APP-0285](../issues-done/257-APP-0285-edit-opens-several-files.done) (2026-12-24). `fm`'s editor has them too.
- **Step 1, regular expressions:** done in [257-APP-0286](../issues-done/257-APP-0286-regular-expressions-in-edit.done) (2026-12-24), with an engine of our own (`mind::regex`) instead of `regex-automata`: search and replace with groups, whole words, cases, in the selection, asking at each place.
- **Step 1, the search across a directory:** done in [257-APP-0287](../issues-done/257-APP-0287-a-search-across-files.done) (2026-12-24), and `grep` takes the same expressions. That ends step 1.
- **Step 2, whole lines and brackets:** done in [257-APP-0307](../issues-done/257-APP-0307-lines-and-brackets-in-edit.done) (2026-12-25): indentation by the file's own step, comments, lines duplicated, deleted, moved, joined and sorted, letters' case, the pairs of brackets and new lines that go by them.
- **Step 2, columns and several cursors:** done in [257-APP-0308](../issues-done/257-APP-0308-columns-and-several-cursors.done) (2026-12-25): a block of columns, a cursor at each place that has the same, in each line or where Ctrl is pressed with the mouse; typing, deleting, moving, copying and pasting at all of them. That ends step 2.
- **Step 5, the system clipboard:** done in [000-APP-0032](../issues-done/000-APP-0032-system-clipboard.done), before this issue's plan reached it.
- **Step 3, large files by window:** done in [257-APP-0309](../issues-done/257-APP-0309-large-files-in-edit.done) (2026-12-25): a file over 8 MiB, up to 2 GiB, stays on the disk and is read as it is needed, in `edit` and in `fm`'s editor. One of 65 MiB was opened, changed and saved in QEMU.
- **Step 3, the hex mode:** done in [257-APP-0310](../issues-done/257-APP-0310-hex-mode-in-edit.done) (2026-12-25): the bytes of a file of any size shown, typed over or inserted, searched, replaced and copied, beside its text in the other pane if wanted. That ends step 3.
- **Step 4, texts not saved:** done in [257-APP-0311](../issues-done/257-APP-0311-texts-not-saved-come-back.done) (2026-12-25): what was typed and not saved is kept beside the typing and offered when the file is opened again, after a crash, a power cut or a window closed in haste.
- **Step 4, changes by other programs:** done in [257-APP-0312](../issues-done/257-APP-0312-files-changed-by-another-program.done) (2026-12-25): noticed by the file's size and time; read again when there are no changes here, asked about at a save when there are.
- **Step 4, files and places of the last time:** done in [257-APP-0313](../issues-done/257-APP-0313-files-and-places-of-last-time.done) (2026-12-25).
- **Step 4, earlier versions:** done in [257-APP-0315](../issues-done/257-APP-0315-earlier-versions-of-a-file.done) (2026-12-25). The fourth step is done.
- **Step 6, settings and own keys:** done in [257-APP-0316](../issues-done/257-APP-0316-settings-and-own-keys.done) (2026-12-25): a dialog for the settings, one that gives any command of the menus another key, and all of it as a text.
- **Step 6, macros:** done in [257-APP-0317](../issues-done/257-APP-0317-macros.done) (2026-12-25): keys taken down and played once, many times or to the end of the text, kept under names and given keys.
- **Step 6, long lines wrapped:** done in [257-APP-0318](../issues-done/257-APP-0318-long-lines-in-rows.done) (2026-12-25): each in as many rows as it takes, by whole words. The sixth step is done.
- **Step 7, the outline:** done in [257-APP-0319](../issues-done/257-APP-0319-functions-and-headings-of-a-file.done) (2026-12-25): the functions, types, sections and headings of a file as a list, narrowed by letters.
- **Step 7, jumps:** done in [257-APP-0320](../issues-done/257-APP-0320-a-file-named-in-a-text.done) (2026-12-25): the file and line that `grep -n` or a compiler names opened from its output, and `edit FILE:LINE:COLUMN`.
- **Step 7, spelling:** done in [257-APP-0321](../issues-done/257-APP-0321-spelling-of-russian-and-english.done) (2026-12-25): Russian and English words marked and gone through, with what may have been meant and one's own words. The seventh step is done.
- **Left:** line endings and encodings converted on request, a BOM kept or dropped, which the plan's steps did not name.

## Acceptance criteria

- **Host tests** for each feature's core: regular expressions against a stated suite, column operations, multiple cursors, the journal's recovery after a cut at every edit.
- **The QEMU `edit` suite** grows with each step: two files in a split view, a regular-expression replace, a 64 MiB file opened and edited, a recovery after the program is killed, the clipboard between `edit` and the shell.
- **Docs:** section 4.2 of `docs/tools/README.md` and `README_RU.md`, the help line and `edit --help`.

## Related

[067](../issues-done/067-editor.done) (the editor), [000-APP-0030](../issues-done/000-APP-0030-syntax-colours-in-edit.done) (syntax colours), [258](258-wysiwyg-document-editor.md) (the WYSIWYG editor).
