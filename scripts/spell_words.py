#!/usr/bin/env python3
"""Makes the words that `edit` checks the spelling with (257-APP-0321) from Hunspell's dictionaries.

    python3 -I scripts/spell_words.py DIRECTORY            writes third_party/spell/{ru,en}.words
    python3 -I scripts/spell_words.py DIRECTORY --check    says whether they are what it would write

The packages below are fetched into DIRECTORY once, and checked by SHA-256. Words of our own that the dictionaries lack
are in third_party/spell/more_{ru,en}.dic. The sources, their licences and the format: third_party/spell/SOURCE.md.
"""
import hashlib
import io
import re
import struct
import sys
import tarfile
import urllib.request
from pathlib import Path

HOME = Path(__file__).resolve().parent.parent / "third_party/spell"
NPM = "https://registry.npmjs.org/dictionary-{0}/-/dictionary-{0}-{1}.tgz"
PACKAGES = {
    "ru": [("ru", "3.0.0", "53fe1b0ff870c35b61dbc957116a15590458d145dbf89126ebf85a13adce0416")],
    # American and British, whose spellings are both taken.
    "en": [("en", "4.0.0", "160cba5e6c0230d43d70b0c929e498566ff2c3c4bcf840318d98ce28e31ee756"),
           ("en-gb", "3.0.0", "67b3ac7f78c31408927b9e4e4f55bbd6a338ae6596a5c09bd937e471694fa218")],
}
LETTERS = {"ru": re.compile("[А-Яа-яЁё]+"), "en": re.compile("[A-Za-z]+(?:'[A-Za-z]+)*'?")}
WORD, UNSUGGESTED = 1, 2


def package(cache, name, version, digest):
    """The rules and the words of a dictionary, as texts."""
    file = cache / f"{name}-{version}.tgz"
    if not file.exists():
        with urllib.request.urlopen(NPM.format(name, version), timeout=120) as answer:
            file.write_bytes(answer.read())
    data = file.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise SystemExit(f"{file}: not the file that was looked at (its SHA-256 differs)")
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        return [tar.extractfile(f"package/index.{kind}").read().decode() for kind in ("aff", "dic")]


def forms(rules, words):
    """Every form of the words, each with whether it may be suggested: suffixes, prefixes and both, as Hunspell has them."""
    affixes, crossed, flags = {}, {}, {}
    for line in rules.split("\n"):
        part = line.split()
        if len(part) == 4 and part[0] in ("SFX", "PFX") and part[3].isdigit():
            affixes[part[1]], crossed[part[1]] = [], (part[0] == "SFX", part[2] == "Y")
        elif len(part) >= 5 and part[0] in ("SFX", "PFX"):
            strip, add = (("" if text == "0" else text) for text in part[2:4])
            if "/" in add:
                raise SystemExit(f"a rule after a rule is not known here: {line}")
            affixes[part[1]].append((strip, add, re.compile(f"(?:{part[4]})$" if part[0] == "SFX" else f"^(?:{part[4]})")))
        elif len(part) == 2:
            flags[part[0]] = part[1]
    found = {}
    for line in words:
        stem, _, own = line.strip().partition("/")
        if not stem or flags.get("ONLYINCOMPOUND", "\0") in own:
            continue
        kind = UNSUGGESTED if flags.get("NOSUGGEST", "\0") in own else WORD
        begun = [(stem, False)]
        for flag in own:
            suffix, _ = crossed.get(flag, (True, False))
            if not suffix:
                begun += [(add + stem[len(strip):], True) for strip, add, fits in affixes[flag] if fits.search(stem) and stem.startswith(strip)]
        every = [word for word, _ in begun]
        for flag in own:
            suffix, both = crossed.get(flag, (False, False))
            for strip, add, fits in affixes.get(flag, ()) if suffix else ():
                every += [word[:len(word) - len(strip)] + add for word, prefixed in begun
                          if (both or not prefixed) and fits.search(word) and word.endswith(strip)]
        for word in every:
            found[word] = max(found.get(word, 0), kind)
    return found


def automaton(words):
    """The smallest automaton of sorted words (Daciuk and others, 2000): its states, each {letter: (what ends there, state)}."""
    register, states, path, last = {(): 0}, [{}, {}], [(1, None)], ""
    ends = [0, 0]

    def freeze(depth):
        while len(path) - 1 > depth:
            child, letter = path.pop()
            key = tuple(sorted(states[child].items()))
            same = register.setdefault(key, child)
            states[path[-1][0]][letter] = (ends[child], same)
    for word in sorted(words):
        shared = 0
        while shared < min(len(word), len(last)) and word[shared] == last[shared]:
            shared += 1
        freeze(shared)
        for letter in word[shared:]:
            states.append({})
            ends.append(0)
            path.append((len(states) - 1, letter))
        ends[path[-1][0]] = words[word]
        last = word
    freeze(0)
    return states


def packed(words):
    """The file: see SOURCE.md."""
    letters = "".join(sorted(set("".join(words))))
    states = automaton(words)
    order, place, at = [1], {0: 0}, 1
    for state in order:
        if state in place:
            continue
        place[state] = at
        at += len(states[state])
        order += [child for _, (_, child) in sorted(states[state].items()) if child not in place]
    edges, written = [0], set()
    for state in order:
        if state in written or not states[state]:
            continue
        written.add(state)
        line = sorted(states[state].items())
        edges += [letters.index(letter) | end << 6 | (index == len(line) - 1) << 8 | place[child] << 9 for index, (letter, (end, child)) in enumerate(line)]
    if len(letters) > 64 or len(edges) >= 1 << 23 or len(edges) != at:
        raise SystemExit("the words do not fit the format")
    return struct.pack("<8sHHI", b"MINDSPL1", len(letters), 0, len(edges)) + struct.pack(f"<{len(letters)}H", *map(ord, letters)) + struct.pack(f"<{len(edges)}I", *edges)


def made(language, cache):
    words = {}
    texts = [package(cache, *one) for one in PACKAGES[language]]
    more = [line for line in (HOME / f"more_{language}.dic").read_text(encoding="utf-8").split("\n") if not line.startswith("#")]
    # The first line of a dictionary is how many words it has.
    for rules, lines in [(rules, lines.split("\n")[1:]) for rules, lines in texts] + [(texts[0][0], more)]:
        for word, kind in forms(rules, lines).items():
            for one in {word, word.replace("ё", "е")} if lines is more else {word}:
                words[one] = max(words.get(one, 0), kind)
    words = {word: kind for word, kind in words.items() if LETTERS[language].fullmatch(word)}
    # Forms such as "бельёа" come of rules given to words they are not for: with `е` for `ё` they are not there.
    words = {word: kind for word, kind in words.items() if "ё" not in word or word.replace("ё", "е") in words}
    data = packed(words)
    print(f"{language}: {len(words)} words, {len(data)} bytes, SHA-256 {hashlib.sha256(data).hexdigest()}")
    return data


def main():
    if len(sys.argv) not in (2, 3) or sys.argv[2:] not in ([], ["--check"]):
        raise SystemExit(__doc__)
    same = True
    for language in PACKAGES:
        data, file = made(language, Path(sys.argv[1])), HOME / f"{language}.words"
        if sys.argv[2:]:
            same &= file.read_bytes() == data
        else:
            file.write_bytes(data)
    if not same:
        raise SystemExit("third_party/spell is not what the script makes")


if __name__ == "__main__":
    main()
