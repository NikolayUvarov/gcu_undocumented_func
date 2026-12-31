#!/usr/bin/env python3
"""Writes cases.txt: random expressions and texts with what Python's `re` finds, for tests/regex_host.rs (257-APP-0286).

    python3 -I make.py > cases.txt

A line is options, expression, text and matches, with tabs between them; a line's end in a text is written `¶`. The options are
`i` (cases ignored), `w` (whole words) and `n` (the groups are not compared: a repeated part may match nothing, and then
Python's last turn of the loop is its own). A match is `start-end` in bytes with its groups after `/`, `-` for one that took no part.
"""
import random
import re

rng = random.Random(286)
TEXT = "aabbcA B_1 2éЖжд世.-¶"
# What is written here, and the same for Python: there `.` leaves out only LF, but classes and \s do not, and \d is any digit.
ATOMS = [(c, re.escape(c)) for c in "abcABéЖж世_1"] + [
    (".", "."), (r"\d", "[0-9]"), (r"\D", r"[^0-9\n]"), (r"\w", r"\w"), (r"\W", r"[^\w\n]"), (r"\s", r"[^\S\n]"), (r"\S", r"\S"),
    ("[abc]", "[abc]"), ("[^ab]", r"[^ab\n]"), ("[a-cж]", "[a-cж]"), ("[]a]", r"[\]a]"), ("[^]a]", r"[^\]a\n]"), (r"[\d_-]", r"[0-9_\-]"),
    (r"[^\w]", r"[^\w\n]"), (r"\.", r"\."), (r"\n", r"\n"), (r"[a\n]", r"[a\n]"), (r"\x61", "a"), (r"\u0436", "ж"), (r"\u{4E16}", "世")]
EDGES = [("^", "^"), ("$", "$"), (r"\b", r"\b"), (r"\B", r"\B")]
TIMES = ["*", "+", "?", "{2}", "{1,2}", "{0,2}", "{2,}", "{,2}"]


class Made:
    def __init__(self):
        self.groups, self.loose = 0, False

    def either(self, depth):
        ways = [self.sequence(depth) for _ in range(rng.choice([1, 1, 1, 2, 3]))]
        return "|".join(w[0] for w in ways), "|".join(w[1] for w in ways), any(w[2] for w in ways)

    def sequence(self, depth):
        parts = [self.part(depth) for _ in range(rng.choice([0, 1, 1, 2, 2, 3]))]
        return "".join(p[0] for p in parts), "".join(p[1] for p in parts), all(p[2] for p in parts)

    def part(self, depth):
        if rng.random() < 0.08:
            return (*rng.choice(EDGES), True)
        if depth and rng.random() < 0.35:
            kept = rng.random() < 0.6 and self.groups < 9
            self.groups += kept
            ours, theirs, empty = self.either(depth - 1)
            ours, theirs = ("(" if kept else "(?:") + ours + ")", ("(" if kept else "(?:") + theirs + ")"
        else:
            (ours, theirs), empty = rng.choice(ATOMS), False
        if rng.random() < 0.35:
            times, few = rng.choice(TIMES), "?" if rng.random() < 0.3 else ""
            self.loose |= empty
            return ours + times + few, theirs + times.replace("{,", "{0,") + few, empty or times[0] in "*?" or times[1:2] in ("0", ",")
        return ours, theirs, empty


def matches(expression, text):
    """All matches; an empty one right after the last is passed over."""
    found, at, end = [], 0, None
    while at <= len(text):
        match = expression.search(text, at)
        if match and match.start() == match.end() == end:
            match = expression.search(text, at + 1) if at < len(text) else None
        if not match:
            break
        found.append(match)
        at = end = match.end()
    return found


count = 0
while count < 6000:
    made = Made()
    ours, theirs, _ = made.either(3)
    if len(ours) > 60:
        continue
    fold, words = rng.random() < 0.3, rng.random() < 0.15
    options = "i" * fold + "w" * words + "n" * made.loose
    text = "".join(rng.choice(TEXT) for _ in range(rng.choice([0, 1, 3, 8, 20, 40]))).replace("¶", "\n")
    # Before 3.14 Python's \B did not match in an empty text.
    if not text and r"\B" in ours:
        continue
    expression = re.compile(rf"\b(?:{theirs})\b" if words else theirs, re.MULTILINE | (re.IGNORECASE if fold else 0))
    bytes_at = lambda at: len(text[:at].encode())
    span = lambda match, group: "-" if match.start(group) < 0 else f"{bytes_at(match.start(group))}-{bytes_at(match.end(group))}"
    out = ["/".join(span(match, group) for group in range(expression.groups + 1)) for match in matches(expression, text)]
    print(options, ours, text.replace("\n", "¶"), " ".join(out), sep="\t")
    count += 1
