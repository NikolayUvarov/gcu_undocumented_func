# The words `edit` and `write` check the spelling with (257-APP-0321, 258-APP-0345)

`ru.words` and `en.words` are lists of Russian and English words, embedded in `edit.elf`, `fm.elf` and `write.elf` and read where they lie by `mind::spell` (`libmind/src/spell.rs`). **They are modified versions of the dictionaries below,** made by `scripts/spell_words.py`.

## Sources

The dictionaries of Hunspell, as the npm packages of [wooorm/dictionaries](https://github.com/wooorm/dictionaries) have them, fetched on 2026-12-25 from `https://registry.npmjs.org/dictionary-<name>/-/dictionary-<name>-<version>.tgz`. Only `index.aff`, `index.dic` and `license` of each are used.

| Package | What it is | SHA-256 of the package |
|---|---|---|
| `dictionary-ru` 3.0.0 | Russian, Copyright (c) 1997-2008, Alexander I. Lebedev; BSD with three clauses and one more: modified versions are to be marked as such ([text](../../LICENSES/BSD-3-Clause-spelling-ru.txt)) | `53fe1b0ff870c35b61dbc957116a15590458d145dbf89126ebf85a13adce0416` |
| `dictionary-en` 4.0.0 | American English from SCOWL, version 2020.12.07, Copyright 2000-2018 by Kevin Atkinson, with parts of others ([text](../../LICENSES/SCOWL-spelling-en.txt)) | `160cba5e6c0230d43d70b0c929e498566ff2c3c4bcf840318d98ce28e31ee756` |
| `dictionary-en-gb` 3.0.0 | British English, the same source and licence; its text differs from the American one only in the build's date and command | `67b3ac7f78c31408927b9e4e4f55bbd6a338ae6596a5c09bd937e471694fa218` |

## What was changed

- **Every form of a word is written out** by the rules of `index.aff`; the rules themselves are not in the files.
- **American and British words are one list.**
- **Dropped:** words with anything but letters and apostrophes (English ones with digits), and 242 Russian forms with `ё` that come of a rule given to a word it is not for, such as `бельёа`. They are told by their form with `е`, which is not there.
- **Added:** our own words, mostly of computing, from `more_ru.dic` and `more_en.dic`. They are ours, under the project's licence, with the letters of the dictionaries' rules after `/`.

## The files

| File | Words | Bytes | SHA-256 |
|---|---|---|---|
| `ru.words` | 1 440 562 | 795 340 | `5cca364da9c0eb9a53a2f2b0fe70aab9b151ea56290021f76978fc4fd484f53e` |
| `en.words` | 127 631 | 357 518 | `48e990a87f771da6976487082f1cbd9e2d734bcc5227d12f0e78f60cdebcaf77` |

To make them again, or to see that they are what the script makes (the packages are fetched into the directory named, once):

```sh
python3 -I scripts/spell_words.py DIRECTORY
python3 -I scripts/spell_words.py DIRECTORY --check
```

## Format

The smallest automaton that has the words and no others. Numbers are little-endian.

| Bytes | What |
|---|---|
| 8 | `MINDSPL1` |
| 2 | How many letters there are, at most 64 |
| 2 | 0 |
| 4 | How many edges there are, with the first one, which is not used |
| 2 for each letter | The letters, in the order of their codes |
| 4 for each edge | Bits 0 to 5: the letter's number. Bits 6 and 7: what ends with it: 0 nothing, 1 a word, 2 a word that is never suggested. Bit 8: the last edge of its state. Bits 9 to 31: the first edge of the state it leads to, 0 if nothing goes on |

A state is its edges, one after another, in the order of the letters. The words begin at edge 1.
