# Regular expressions for an editor: a matcher without backtracking, and where it differs from Python's

What [257-APP-0286](../issues-done/257-APP-0286-regular-expressions-in-edit.done) learned while writing `mind::regex` (`libmind/src/regex.rs`). Figures were measured on 2026-12-24 with the code of that task, on the host (x86-64, one core, `rustc -O`) unless said otherwise.

## The method

- **Source:** Russ Cox, [Regular Expression Matching: the Virtual Machine Approach](https://swtch.com/~rsc/regexp/regexp2.html) (2009), which describes the matcher of Rob Pike's `sam` editor. The method is taken, no code.
- **How it works:** the expression becomes a program of a few kinds of steps (a character, a class, a choice, a jump, a saved place). All its threads walk the text together, one character at a time, and no two threads stand at one step. So a search costs at most the text's length times the program's length, whatever the expression.
- **What a backtracking matcher does instead:** tries one way to the end, then the next. Expressions such as `(a*)*b` then take time that doubles with each character of the text. Here `(a*)*b`, `(a|aa)+$b` and `(a+a+)+b` go over 5000 letters `a` at once (`tests/regex_host.rs`).
- **The price:** no back references (`\1` in the expression) and no look-around, which this method cannot do.
- **The first alternative wins,** as in Perl and Python, because threads are kept in the order in which a backtracking matcher would try them.

## Two things that are easy to get wrong

- **`x*` where `x` may be empty.** Compiled as "choose, `x`, jump back to the choice", it finds more than Perl and Python do: `(?:|a)*` in `a` gives `a` instead of nothing. Compiled as `(x+)?`, whose loop ends after `x`, it gives the same as they do.
- **The table of bytes a match may begin with** (it lets the search skip most of a text). When letters' cases are ignored, some capitals are not what `to_uppercase` gives: `İ`, `ϴ`, `ẞ` and the Kelvin sign `K` become `i`, `θ`, `ß` and `k` in lower case, and nothing leads back to them. The test goes through every character that has a lower case.

## Against Python's `re`

`tests/data/regex/make.py` makes 6000 random expressions and texts and writes what Python 3.13.18 finds; all matches agree, and so do the groups where no repeated part may be empty. To get there the two must be told the same:

| What | Python | Here |
|---|---|---|
| `[^a]`, `\s`, `\W`, `\D` at a line's end | match it | do not: a match stays in its line unless the expression has `\n` |
| `\d` | any digit of Unicode | 0 to 9 |
| An empty match right after the last one: `x*` replaced with `-` in `axxb` | found: `-a--b-` (Perl and JavaScript too) | passed over, as GNU `sed` does: `-a-b-` |
| `\B` in an empty text | does not match before 3.14 | matches |
| `(a*)*`: what the group keeps | the last, empty turn of the loop | the last turn that took something |

A line may end in CR LF: `$` is before it, `\n` takes both characters, and `.` neither.

## Lines of a large text, as `grep` wants them

[257-APP-0287](../issues-done/257-APP-0287-a-search-across-files.done), `search/src/grep.rs`: the text is searched in blocks of 64 KiB of whole lines, not line by line. Where nothing matches, the block is passed over at the speed of the table of first bytes.

- **Why it finds the same lines:** a match within one line is also a match of the block at the same place, since `^`, `$` and `\b` look at the line's end in both. So the first match in the block is not after the first line that matches.
- **The exception** is an expression with `\n`, whose match may go over a line's end. The line it begins in is then searched by itself, and the search goes on from the next line.
- **Checked** by 4000 random texts and expressions against a search of each line by itself (`tests/search_host.rs`).
- **Time over 7.4 MiB of 165 000 lines,** the best of five runs on the host, before (`mind::pattern`, line by line) and after:

| Expression | Before | After |
|---|---|---|
| `zebra`, in no line | 44 ms | 7 ms |
| the same with `-i` | 87 ms | 7 ms |
| `a`, in every line | 31 ms | 22 ms |
| `[0-9]*77 of`, in 5466 lines | 94 ms | 52 ms |
| `^line.*9$`, in no line, though each begins as it asks | 48 ms | 187 ms |

The last row is the price of threads: `.*` keeps one alive to each line's end, where the backtracking matcher tries `9` from the end of the line back and gives up.

## Figures

- **Replacing 165 000 matches** in a text of 7.4 MiB: 60 ms for `line`, 150 ms for `line (\d+) of a (\w+)`, cases ignored. In QEMU x86-64 without KVM the second took 3 s in `edit`, with its drawing and the test's own waiting.
- **The same by the editor's code before this task:** 0.23 s for 10 000 matches, 0.94 s for 20 000 and 4.3 s for 40 000, that is, by the square of their number: each place was a piece of its own, and the list of pieces was searched and moved for each. The new text of many places is written as one piece.
- **`edit.elf`** grew from 346 to 409 KiB (x86-64). How much of it is the matcher was not measured.

## Not tried

`regex-automata` without `std`, which issue 257's plan named as an example. An editor's rules for line ends and the bound on a program's size were simpler to have in 500 lines of our own than to add to a dependency. Its speed on plain texts, where it has faster searches for a fixed string, was not compared.
