# 258-APP-0349 — `write`: the numbers of inner lists that go on in `.odt` files

**Type:** defect · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** open · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-11.5, MC-12.1

Found by [258-APP-0347](../issues-done/258-APP-0347-tracked-changes-in-write.done) on 2026-12-26; it was there since [258-APP-0341](../issues-done/258-APP-0341-opendocument-texts-both-ways.done) and has nothing to do with changes.

## Problem

After a plain paragraph LibreOffice writes a list that goes on at its second level so:

```xml
<text:list text:continue-numbering="true"><text:list-item><text:list><text:list-item><text:p>…
```

The outer item holds the inner list and nothing else: LibreOffice gives it no number of its own, and the inner numbers go on. `write` takes it for an item: it shows its sign and a number, begins the inner list at 1 (`2. 1. text`), and writes that when the list is written anew. Of 80 files that LibreOffice made, at least two have such lists (`0017.odt`, `0070.odt` of the sample of 0347). An untouched list stays as it was in the file.

## Plan

- A list whose first item says nothing and begins with a list, and that goes on, gives its inner list the last number of that level; the outer item is not counted and shows no sign.
- The same when it is written, so that LibreOffice counts as before.

## Acceptance criteria

- [ ] The numbers of such lists are those LibreOffice shows, in both views, and stay so in a file written anew.
- [ ] Documents of dice still go through both files without a loss.

## Related

- [258](258-wysiwyg-document-editor.md), [knowledge/58](../knowledge/58-opendocument-texts-changed-in-place.md)
