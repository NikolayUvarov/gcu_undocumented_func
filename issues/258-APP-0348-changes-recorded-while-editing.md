# 258-APP-0348 — `write`: what is done to a text is recorded as a change

**Type:** task, tools · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** next · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-4.1, MC-11.3, MC-11.5, MC-12.1, MC-12.3

The eleventh part of [258](258-wysiwyg-document-editor.md), after [258-APP-0347](../issues-done/258-APP-0347-tracked-changes-in-write.done), and the other half of "Tracked changes" in its section 4.

## Problem

`write` shows the changes that others recorded and settles them, but what is typed in it is recorded nowhere. Somebody who gets a text with the request to record changes (`w:trackRevisions`, `text:track-changes`) sends it back with words nobody can tell from the others.

## Plan

- **A switch,** "changes recorded / not", in the menu Review and by a key. It belongs to the document, so it is read from its file and written into it: `w:trackRevisions` in `.docx`, `text:track-changes` in `.odt`, a line of its own in our Markdown.
- **While it is on:** what is typed, pasted or put in is marked as put in by the user; what is deleted stays and is marked as taken out, but for what the same user put in, which goes. Ends of paragraphs are marked as words are.
- **What is not recorded** (looks, lists, tables' rows and columns, headings) is done as before, and said once.
- **The name** is the one under one's comments, asked for when the switch is first turned on.

## Acceptance criteria

- [ ] With the switch on, any edit followed by "take all changes back" gives the text as it was, and by "accept all" the text as it would be without the switch, on documents of dice.
- [ ] Typing, deleting by letters, words and paragraphs, cutting, pasting, and replacing all go through it; each is one step to undo.
- [ ] The switch comes back from a file of each of the three kinds, and LibreOffice has it as well.
- [ ] What is not recorded is told.

## Related

- [258-APP-0347](../issues-done/258-APP-0347-tracked-changes-in-write.done), [258-APP-0346](../issues-done/258-APP-0346-comments-in-write.done)
