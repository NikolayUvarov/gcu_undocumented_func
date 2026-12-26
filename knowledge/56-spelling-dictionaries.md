# Checking the spelling of Russian and English: Hunspell's dictionaries as automata, compared with Hunspell

What [257-APP-0321](../issues-done/257-APP-0321-spelling-of-russian-and-english.done) learned while writing `mind::spell` (`libmind/src/spell.rs`) and `edit/src/spelling.rs`. Measured on 2026-12-25 in a container on x86-64, one core, `rustc -O`, unless said otherwise. The dictionaries, their licences and the format of our files: [third_party/spell/SOURCE.md](../third_party/spell/SOURCE.md).

## The dictionaries

- **Hunspell's form:** `index.dic` has stems with letters after `/`, `index.aff` says what each letter adds or takes away. Russian: 146 thousand lines and 71 KB of rules; English: 49 thousand lines and 3 KB.
- **None of the three has rules after rules.** The English ones have compounds only for ordinal numbers (`21st`), and one conversion of input, of `’` to `'`. So all the forms can be written out, and a program needs no rules.
- **How many:** 1.44 million forms of Russian, 127 thousand of American and British English together.
- **Wrong forms in the Russian one:** 242 with `ё`, such as `бельёа`: a rule made for `е` given to a word that has it as `ё`. The same form with `е` is not among the words, which tells them from the right ones.
- **The Russian one is of 2008 and before:** it lacks the plural of `чат`, `контекст` and `сущность`, and `кэширование` altogether. 400 lines of ours add what this repository's documents and a list of computing words needed; for English, 595.

## Size

| What | Russian | English |
|---|---|---|
| `index.dic` and `index.aff` | 3 544 427 bytes | 554 848 (American alone) |
| The smallest automaton, 4 bytes an edge | 795 340 | 357 518 (with British) |
| The automaton deflated by zlib at level 9 | 500 049 | 239 495 |

- **The method:** Daciuk, Mihov, Watson and Watson, [Incremental Construction of Minimal Acyclic Finite-State Automata](https://aclanthology.org/J00-1002/) (2000): words in order, each state looked up among those already made. The method is taken, no code. Python makes both files in 16 seconds.
- **Russian endings are what it lives on:** 1.44 million words take 0.55 bytes each, English ones 2.8.
- **Read where it lies,** it needs no memory and no time at the start.

## Decisions, against libhunspell 1.7

Words of the dictionaries, as many spoiled by one letter, and some of both with a capital and in capitals; the same dictionaries on both sides, ours with our additions.

| | Words | Known to both | To ours alone | To Hunspell alone |
|---|---|---|---|---|
| Russian | 159 521 | 83 665 | 42 | 17 |
| English | 157 591 | 84 498 | 1532 | 15 |

- **Ours alone, on purpose:** words with a first part that goes with any (`микросхема` from `схема`; `multi-`, `un-` before an English word of five letters or more), `е` for `ё`, an apostrophe after a word, words of our own. Words in capitals of up to five letters count as abbreviations.
- **Hunspell alone:** the wrong forms above, and names with a capital inside when they are all in capitals (`MCFADDEN`, `YOUTUBE`).
- **The price of first parts:** a wrong word that is one of them and a word passes. `не` before a verb is not such a part: `незнаю` is two words.

## Suggestions

The automaton is walked with a row of Damerau's and Levenshtein's distance for each letter gone on by, and left where every value in the row is over the limit. Costs are of whole numbers, 10 for a letter left out or put in.

| Pairs of a mistake and what was meant | Pairs | | The first right | Among five | Among eight |
|---|---|---|---|---|---|
| Wikipedia's list of common misspellings, English | 4305 | ours | 80.4 % | 93.1 % | 93.4 % |
| | | Hunspell | 82.4 % | 93.8 % | 94.0 % |
| Russian, as words sound | 4000 | ours | 96.8 % | 99.8 % | 99.8 % |
| | | Hunspell | 67.3 % | 95.6 % | 98.1 % |
| Russian, one letter anywhere | 3684 | ours | 77.3 % | 97.0 % | 98.9 % |
| | | Hunspell | 82.0 % | 98.8 % | 99.6 % |
| Russian, a neighbour on the keyboard | 3902 | ours | 89.2 % | 99.6 % | 99.9 % |
| | | Hunspell | 81.1 % | 98.2 % | 99.4 % |

- **Mistakes that pass as words** are counted as not suggested for: of Wikipedia's 46 with us and 18 with Hunspell, about half of the 46 for the first parts above (`preample`, `intergrated`); of the Russian ones 9, 1 and 2 with us and none with Hunspell.

- **Where the pairs are from:** Wikipedia's [list of common misspellings](https://en.wikipedia.org/wiki/Wikipedia:Lists_of_common_misspellings/For_machines) (CC BY-SA; used for measuring only, not kept here). The Russian ones are made: words of this repository's documents with vowels, `тся` and `ться`, doubled letters and voiced consonants changed as they sound, or with one letter changed, left out, put in or turned round.
- **What made the difference:**
  - *Costs by sound:* `о` for `а`, `е` for `и`, `шь` for `ш`, a doubled letter cost about half of what others do. Hunspell takes such pairs from the dictionary's `REP` lines; the English one has 90 of them, the Russian one none.
  - *Neighbours on the keyboard* cost less than letters far apart.
  - *The first letter* is mistaken less often in what people write, so a change there cost 3 more at first. Against words spoiled anywhere this lost 1.5 to 2 of a hundred among five, and gained 0.1 with Wikipedia's. It costs 1 more now.
  - *A few mistakes are far from what is meant* (`вообщем`, `щас`), so 12 of them are a list.
- **No frequencies:** the dictionaries do not say how often a word is used, so `ула` gives `юла` before `угла`. A list of frequencies would mend it, at the cost of another file and its licence.
- **Speed:** 0.3 to 0.5 ms a word on the average and 3.4 at the worst. The same four lists took Hunspell 18 to 73 ms a word, which looks for n-grams through the whole dictionary when its simple changes find nothing.

## What to look at in a text

Most of what a dictionary does not know in a technical text is no mistake. The rules of `edit/src/spelling.rs` were made by looking at what stood out in this repository, with the numbers after them:

| Text | Words | Marked | Different | Time |
|---|---|---|---|---|
| Russian documents, 39 files | 133 610 | 569 | 170 | 0.2 s |
| English documents, 2027 files | 1 875 686 | 8585 | 1492 | 1.7 s |
| Comments of 1936 Rust files | 2 054 241 | 2909 | 825 | 4.6 s |

- **What is left out:** code and addresses in Markdown, words with digits, `_` or a capital inside, options, paths, and Latin words with a sign of a program beside them (`=`, `<`, `\`, `` ` ``, `~`, `$`, `%`, `&`, `#`).
- **What is still marked** is nearly all names (`Effector`, `Marain`) and terms of the trade, which one takes for one's own with a key.
- **The word being typed** is not marked, else every word would be red until its last letter.
