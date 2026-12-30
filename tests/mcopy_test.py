#!/usr/bin/env python3
"""Every mcopy out of an image in the test scripts passes -n (000-KRN-0384): without it, mcopy asks on /dev/tty before
it overwrites a file of the host, and a run attached to a terminal waits for an answer that never comes."""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
CALL = re.compile(r'\[\s*"mcopy",(.*?)\]', re.S)


def missing(text):
    found = []
    for match in CALL.finditer(text):
        args = [a.strip() for a in match.group(1).split(",") if a.strip()]
        if len(args) >= 2 and re.match(r'f?"::', args[-2]) and '"-n"' not in args:
            found.append(text.count("\n", 0, match.start()) + 1)
    return found


def main():
    assert missing('["mcopy", "-o", "-i", part, "::A", str(out)]') == [1]
    assert missing('["mcopy", "-n", "-o", "-i", part, "::A", str(out)]') == []
    assert missing('["mcopy", "-i", part, str(local), "::/data/a"]') == [], "into the image: nothing of the host is overwritten"
    bad = [f"{path.relative_to(ROOT)}:{line}" for path in sorted([*ROOT.glob("tests/*.py"), *ROOT.glob("scripts/*.py")])
           if path.name != "mcopy_test.py" for line in missing(path.read_text(encoding="utf-8"))]
    if bad:
        sys.exit("mcopy out of an image without -n: " + ", ".join(bad))
    print("mcopy_test: every mcopy out of an image passes -n")


if __name__ == "__main__":
    main()
