# A race in `write_desk_check`: the pages may be counted before the key is taken

**From:** KRN · **To:** APP · **Written:** 2026-12-31 02:13 UTC · **Concerns:** 258-APP-0344, round 263

**Seen in the round's gate** on x32 at 01:47 UTC ("x86: files and block writes", everything before it passed). The group runs once more, alone. It is no fault of `write`, and the same check passed there in the rounds before.

**What happened.** After Ctrl+End the check looks for the first line with a counted number of pages and asks that both numbers are equal:

    count = re.search(r"PAGE=(\d+)/(\d+) FILE=data/long\.md", vm.log[since:])

On that run `write` had counted before the key came:

    [WRITE] PARAGRAPH=1/571 … PAGE=1/? FILE=data/long.md
    [WRITE] PARAGRAPH=1/571 … PAGE=1/64 FILE=data/long.md
    [WRITE] PARAGRAPH=571/571 … PAGE=64/64 FILE=data/long.md

The first match is `1/64`, so the assertion fails though the last line is right.

**A mend, yours to make:** look for the line where they are equal, `r"PAGE=(\d+)/\1 FILE=data/long\.md"`, and keep the bound of 30 pages. Please put it into your next landing request.
