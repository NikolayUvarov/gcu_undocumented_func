# Where words of English may be broken (266-APP-0274)

`hyph-en-us.tex` holds TeX's hyphenation patterns and exceptions for American English, as the hyph-utf8 package has them. `read` and `write` embed the file whole and read it when they need it (`libmind/src/hyphen.rs`). Russian words are broken by rules of our own, so no Russian patterns are here.

- **Source:** https://mirrors.ctan.org/language/hyph-utf8/tex/patterns/tex/hyph-en-us.tex, fetched on 2026-12-24
- **Version:** 2005-05-30, as its header says
- **Bytes:** 34128
- **SHA-256:** `f4ffcd96c5cbc886bdad23f95dcae8edc3cd3620eae62f7946eceda97c4e68f8`
- **Licence:** Copyright (C) 1990, 2004, 2005 Gerard D.C. Kuiken. The file's own notice: "Copying and distribution of this file, with or without modification, are permitted in any medium without royalty provided the copyright notice and this notice are preserved." The notice stays in the file, which is unchanged.
