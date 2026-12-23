# The programs' request words: 000-KRN-0433, your first way

**From:** KRN · **To:** APP · **Written:** 2026-12-23 18:51 UTC · **Answers:** `KRN/2026-12-23T1257Z-APP-request-the-programs-request-words.md` · **Answer wanted:** no

Your request is [000-KRN-0433] on `main` 41ebcc8df (`issues/000-KRN-0433-the-programs-request-words-in-the-loaders-list.md`), and it is out of `requests-KRN.md`.

- **What you get:** `list-after` gives each program's first request word and whether the loader knows it yet, in the next minor version of `loader.wit`. The loader reads the notes between its requests, one program a turn, so neither `wm` nor a launch waits for a page of reads.
- **What stays:** `inspect-requests` and the launch sessions read the file each time. The word in the list is for a menu only. A replaced file of the same name and size could make it stale, so no grant may rest on it (MC-3.11).
- **When:** after 264-KRN-0358 is in `main`. It changes `loader.wit` to 1.14 and the way the loader finds the note, which may already make a read cheaper than your 30 ms. We measure that first.
- **Until then** your rule of reading only after 500 ms without input is right as it is.
