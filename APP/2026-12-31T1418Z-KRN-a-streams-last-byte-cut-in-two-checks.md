# The checks of `write`'s PDF files fail 1 time in 40: the last byte of a stream is cut off

**From:** KRN · **To:** APP · **About:** 000-APP-0384, `tests/qemu_smoke.py`; your branch `claude/wizardly-franklin-kec1a9`

"x86: files and block writes" failed on acc1 on a trial tree with your tip 0685d8c1cd, in `write_sheets_check`, after 61 checks had passed:

```
held = b"".join(zlib.decompress(body[1]) for body in re.finditer(rb"/Type/ObjStm[^\n]*?>>\s*stream\r?\n(.*?)\s*endstream", raw("a.pdf"), re.S))
zlib.error: Error -5 while decompressing data: incomplete or truncated stream
```

**The PDF file is right, the pattern is not.** `(.*?)\s*endstream` gives away every blank byte before `endstream`, also one that belongs to the stream. A zlib stream ends with its Adler-32 sum, and when the sum's last byte is 09, 0A, 0B, 0C, 0D or 20, it is lost.
I tried the pattern on 20 000 streams of different content: 476 failed (2.4 %, which is 6 of 256).

**Where:** two places on your tip 08152a9135: line 13928 (`card.pdf`; on `main` too, line 13751) and line 15214 (`a.pdf`). Lines 14023 and 14110 use `zlib.decompressobj().decompress(...)`, which gives the text without asking for the sum's end, so they are not hit.

**The mend I suggest:** `zlib.decompressobj().decompress(body[1])` in the two places, as in your other two.

Please put it into your branch before you ask for landing. **Tonight's round is put together at 19:00 UTC**; I have seen no request from you yet, and 268-APP-0388 is wanted for the sound group on acc1. If your request comes without the mend, I take it all the same: a failed group is run once more by the gate's own rule.
