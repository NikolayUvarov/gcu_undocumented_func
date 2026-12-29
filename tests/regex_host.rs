//! Host tests of `mind::regex` (257-APP-0286): against what Python's `re` finds (tests/data/regex), what is refused and
//! where, whole words and cases, line ends, replacements, and a time that grows with the text only.
extern crate alloc;
#[allow(dead_code)]
#[path = "../libmind/src/regex.rs"]
mod regex;

use regex::{Options, Regex, Replacement, Search, Stopped};

const PLAIN: Options = Options { ignore_case: false, whole_words: false };
const FOLD: Options = Options { ignore_case: true, whole_words: false };
const WORDS: Options = Options { ignore_case: false, whole_words: true };

// Every match with its groups.
fn all(regex: &Regex, text: &[u8]) -> Vec<Vec<Option<(usize, usize)>>> {
    let (mut search, mut out) = (Search::new(regex), Vec::new());
    let mut found = search.find(text, 0, &mut || false).unwrap();
    while let Some((_, end)) = found {
        out.push((0..=regex.groups()).map(|index| search.group(index)).collect());
        found = search.after(text, end, &mut || false).unwrap();
    }
    out
}
fn found<'t>(pattern: &str, options: Options, text: &'t str) -> Vec<&'t str> {
    let regex = Regex::new(pattern, options).unwrap_or_else(|e| panic!("{pattern}: {e:?}"));
    all(&regex, text.as_bytes()).iter().map(|groups| { let (start, end) = groups[0].unwrap(); &text[start..end] }).collect()
}
fn replaced(pattern: &str, with: &str, text: &str, newline: &str) -> String {
    let regex = Regex::new(pattern, PLAIN).unwrap();
    let with = Replacement::new(with, &regex, newline).unwrap();
    let (mut search, mut out, mut last) = (Search::new(&regex), Vec::new(), 0);
    let mut found = search.find(text.as_bytes(), 0, &mut || false).unwrap();
    while let Some((start, end)) = found {
        out.extend_from_slice(&text.as_bytes()[last..start]);
        assert!(with.write(&search, &text.as_bytes(), &mut out, 1 << 20));
        last = end;
        found = search.after(text.as_bytes(), end, &mut || false).unwrap();
    }
    out.extend_from_slice(&text.as_bytes()[last..]);
    String::from_utf8(out).unwrap()
}

#[test]
fn finds_what_python_finds() {
    let (mut cases, mut matches) = (0, 0);
    for (number, line) in include_str!("data/regex/cases.txt").lines().enumerate() {
        let mut fields = line.split('\t');
        let (options, pattern, text, want) = (fields.next().unwrap(), fields.next().unwrap(), fields.next().unwrap().replace('¶', "\n"), fields.next().unwrap());
        let regex = Regex::new(pattern, Options { ignore_case: options.contains('i'), whole_words: options.contains('w') }).unwrap_or_else(|e| panic!("line {}: {pattern}: {e:?}", number + 1));
        let compared = if options.contains('n') { 1 } else { usize::MAX };
        let span = |span: &Option<(usize, usize)>| span.map_or(String::from("-"), |(start, end)| format!("{start}-{end}"));
        let got: Vec<String> = all(&regex, text.as_bytes()).iter().map(|groups| groups.iter().take(compared).map(span).collect::<Vec<_>>().join("/")).collect();
        let want: Vec<String> = want.split(' ').filter(|one| !one.is_empty()).map(|one| one.split('/').take(compared).collect::<Vec<_>>().join("/")).collect();
        assert_eq!(got, want, "line {}: {options} {pattern} in {text:?}", number + 1);
        cases += 1;
        matches += got.len();
    }
    assert!(cases == 6000 && matches > 20_000, "{cases} cases, {matches} matches");
}

#[test]
fn a_match_begins_only_with_a_byte_of_its_table() {
    // Every character that lower case makes `c` is found when cases are ignored, wherever its bytes begin.
    let mut under: std::collections::BTreeMap<char, Vec<char>> = Default::default();
    for c in '\0'..=char::MAX { let mut low = c.to_lowercase(); let first = low.next().unwrap(); if first != c { under.entry(first).or_default().push(c); } }
    assert!(under.len() > 1300);
    for (&low, others) in &under {
        for &c in others.iter().chain([&low]) {
            for text in [c, low] {
                let regex = Regex::literal(&c.to_string(), FOLD).unwrap();
                assert_eq!(all(&regex, format!("  {text}").as_bytes()).len(), 1, "{c:?} in {text:?}");
            }
        }
    }
}

#[test]
fn cases_words_and_lines() {
    assert_eq!(found("привет", FOLD, "Привет, ПРИВЕТ, приветы"), ["Привет", "ПРИВЕТ", "привет"]);
    assert_eq!(found("привет", Options { ignore_case: true, whole_words: true }, "Привет, ПРИВЕТ, приветы"), ["Привет", "ПРИВЕТ"]);
    assert_eq!(found("[а-я]+", FOLD, "ЖУК и жук"), ["ЖУК", "и", "жук"]);
    // An expression's words are tried on until the match is of whole ones.
    assert_eq!(found("a|ab|abc", WORDS, "abc ab a xa"), ["abc", "ab", "a"]);
    // A text that begins or ends with a sign is whole wherever it stands.
    let count = |text: &str, options, inside: &str| all(&Regex::literal(text, options).unwrap(), inside.as_bytes()).len();
    assert_eq!((count("(x", WORDS, "f(x) (xy"), count("x.", WORDS, "x.y ax. xx"), count("x.", PLAIN, "x.y ax. xx")), (1, 1, 2));
    assert_eq!((count("$1\\.*", PLAIN, "a$1\\.*b"), count("a\nb", PLAIN, "a\nb a\r\nb")), (1, 2));
    // CR LF is one line end: `$` is before it, `\n` takes both, and `.` neither.
    let text = "one\r\ntwo\r\n\r\nthree";
    assert_eq!(found(".+$", PLAIN, text), ["one", "two", "three"]);
    assert_eq!(found("^.*$", PLAIN, text), ["one", "two", "", "three"]);
    assert_eq!(found("\\n", PLAIN, text), ["\r\n", "\r\n", "\r\n"]);
    assert_eq!(found("[\\n]", PLAIN, text), ["\r\n", "\r\n", "\r\n"]);
    assert_eq!(found("\\n+", PLAIN, text), ["\r\n", "\r\n\r\n"]);
    assert_eq!(found("\\r\\n", PLAIN, text), ["\r\n", "\r\n", "\r\n"]);
    assert_eq!(found("e\\s*t", PLAIN, "one\ntwo e \tt"), ["e \tt"], "no \\s over a line's end");
    assert_eq!(found("[^,]+", PLAIN, "a,b\nc\r\n,d"), ["a", "b", "c", "d"]);
    assert_eq!(found("a\\rb", PLAIN, "a\rb"), ["a\rb"]);
    // An invalid byte is one character that `.` and what is left out take.
    let bytes = b"a\xFFb a\xD0b a\xD0\xB6b";
    assert_eq!(all(&Regex::new("a.b", PLAIN).unwrap(), bytes).len(), 3);
    assert_eq!(all(&Regex::new("a[^x]b", PLAIN).unwrap(), bytes).len(), 3);
    assert_eq!(all(&Regex::new("\\w", PLAIN).unwrap(), bytes).len(), 7);
}

#[test]
fn replacements() {
    assert_eq!(replaced("(\\w+) (\\w+)", "$2 $1", "one two, три четыре", "\n"), "two one, четыре три");
    assert_eq!(replaced("(a)|(b)", "[$1$2]", "ab c", "\n"), "[a][b] c", "a group that took no part is empty");
    assert_eq!(replaced("b", "${0}1$&$$ \\$0\\\\\\t.", "abc", "\n"), "ab1b$ $0\\\t.c");
    assert_eq!(replaced(";\\s*", ";\\n", "a; b;c", "\r\n"), "a;\r\nb;\r\nc");
    assert_eq!(replaced("$", ".", "a\r\nb\n", "\n"), "a.\r\nb.\n.");
    assert_eq!(replaced("x*", "-", "axxb", "\n"), "-a-b-");
    assert_eq!(replaced("^", "> ", "a\nb", "\n"), "> a\n> b");
    // `$1` with another digit after it is `$1`; a `$` before nothing it knows is itself.
    assert_eq!(replaced("(b)", "$12 $x $", "abc", "\n"), "ab2 $x $c");
    let regex = Regex::new("(a)", PLAIN).unwrap();
    for (with, at) in [("x$2", 1), ("${9}", 0), ("a\\", 1), ("\\q", 0), ("\\1", 0)] { assert_eq!(Replacement::new(with, &regex, "\n").unwrap_err().at, at, "{with}"); }
    // As it is written.
    let (mut search, mut out) = (Search::new(&regex), Vec::new());
    search.find(b"a", 0, &mut || false).unwrap();
    assert!(Replacement::literal("$1\\n").write(&search, &b"a".as_slice(), &mut out, 4) && out == b"$1\\n");
    assert!(!Replacement::literal("x").write(&search, &b"a".as_slice(), &mut out, 4), "over the limit");
}

#[test]
fn what_is_wrong_and_where() {
    let wrong = |pattern: &str| Regex::new(pattern, PLAIN).map(|_| ()).unwrap_err();
    for (pattern, at) in [("ab*?*", 4), ("*a", 0), ("a|+", 2), ("(+)", 1), ("a{2}{3}", 4), ("x(ab", 1), ("ab)", 2), ("a[bc", 1), ("[]", 0), ("[^]", 0), ("я[z-a]", 2), ("[a-\\d]", 1), ("[\\b]", 1),
                          ("ab\\", 2), ("\\q", 0), ("(a)\\1", 3), ("(?=a)", 0), ("(?<n>a)", 0), ("\\x4", 0), ("\\u12G4", 0), ("\\u{110000}", 0), ("\\u{D800}", 0), ("\\u{41", 0), ("a{3,2}", 1), ("a{1001}", 1), ("a{99999999999999999999999}", 1)] {
        let error = wrong(pattern);
        assert_eq!(error.at, at, "{pattern}: {error:?}");
    }
    // Braces that count nothing are characters.
    assert_eq!(found("{a}|b{x}|c{,}|{", PLAIN, "{a} b{x} c{,} {"), ["{a}", "b{x}", "c{,}", "{"]);
    // Both bounds hold: so deep and so long, and no further.
    assert!(Regex::new(&format!("{}a{}", "(".repeat(40), ")".repeat(40)), PLAIN).is_ok());
    assert_eq!(wrong(&format!("{}a{}", "(".repeat(41), ")".repeat(41))).at, 40);
    assert!(Regex::new("a{1000}", PLAIN).is_ok());
    assert_eq!(wrong("(a{1000}){1000}").why, "the expression is too long");
    assert_eq!(wrong("(((a{0,1000}){0,1000}){0,1000}){0,1000}").why, "the expression is too long");
    assert!(Regex::new("((((){1000}){1000}){1000}){1000}", PLAIN).is_err());
    assert!(Regex::new("(?:(?:(?:){1000}){1000}){1000}", PLAIN).is_ok());
    assert!(Regex::literal(&"я".repeat(1000), PLAIN).is_ok());
    // More groups than have a number still group.
    let regex = Regex::new("(a)(b)(c)(d)(e)(f)(g)(h)(i)(j|k)", PLAIN).unwrap();
    assert_eq!(regex.groups(), 9);
    assert_eq!(all(&regex, b"abcdefghik")[0][9], Some((8, 9)));
}

#[test]
fn random_bytes_and_expressions_do_no_harm() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n.max(1) as u64) as usize };
    let signs: Vec<char> = "ab(|)[]{}^$.*+?\\-,:12dwsnbBDxuжé\n".chars().collect();
    let mut good = 0;
    for _ in 0..200_000 {
        let pattern: String = (0..random(12)).map(|_| signs[random(signs.len())]).collect();
        let text: Vec<u8> = (0..random(20)).map(|_| [b'a', b'b', b'\n', b'\r', b'1', 0xD0, 0xB6, 0xFF][random(8)]).collect();
        let Ok(regex) = Regex::new(&pattern, Options { ignore_case: random(2) == 0, whole_words: random(4) == 0 }) else { continue };
        good += 1;
        let mut last = None;
        for groups in all(&regex, &text) {
            let (start, end) = groups[0].unwrap();
            assert!(start <= end && end <= text.len() && last.is_none_or(|last| start >= last && end > last), "{pattern:?} in {text:?}");
            assert!(groups.iter().flatten().all(|&(a, b)| start <= a && a <= b && b <= end), "{pattern:?} in {text:?}: {groups:?}");
            last = Some(end);
        }
    }
    assert!(good > 50_000, "{good}");
}

#[test]
fn time_grows_with_the_text_only() {
    // What takes a backtracking matcher ages.
    let text = "a".repeat(5000);
    for pattern in ["(a*)*b", "(a|a)*b", "(a|aa)+$b", "a?a?a?a?a?a?a?a?a?a?a?a?aaaaaaaaaaaab", "(a+a+)+b"] {
        assert_eq!(all(&Regex::new(pattern, PLAIN).unwrap(), text.as_bytes()).len(), 0, "{pattern}");
    }
    // It asks whether to go on, whether it looks for a beginning or is in the middle of a match.
    let text = "ab".repeat(1 << 20);
    for pattern in ["x", "(ab)*c", "b(ab)*c"] {
        let regex = Regex::new(pattern, PLAIN).unwrap();
        let mut asked = 0;
        assert_eq!(Search::new(&regex).find(text.as_bytes(), 0, &mut || { asked += 1; asked == 3 }), Err(Stopped), "{pattern}");
    }
}

// --- bytes in hexadecimal (257-APP-0310) ----------------------------------------------------------------------------

#[test]
fn bytes_are_found_wherever_they_lie() {
    use regex::{hexadecimal, Regex, Replacement, Search};
    assert_eq!(hexadecimal("4D 5a90\n??"), Ok(vec![Some(0x4D), Some(0x5A), Some(0x90), None]));
    assert_eq!(hexadecimal(" "), Ok(vec![]));
    for (wrong, at) in [("4", 0), ("4D 5", 3), ("4 D", 0), ("4D ?", 3), ("4D ?A", 3), ("0x4D", 0), ("4D,5A", 2), ("жж", 0), ("4D 5ж", 3)] { assert_eq!(Regex::bytes(wrong).unwrap_err().at, at, "{wrong}"); }
    assert_eq!(Replacement::bytes("4D ??").unwrap_err().at, 3);
    let mut seed = 310u64;
    let mut random = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 8) as usize % n };
    // Those that make line ends and characters of several bytes, against every place compared.
    let some = [0u8, b'\r', b'\n', 0xD0, 0xB6, 0xFF, b'a', b'A'];
    let mut found = 0;
    for _ in 0..20_000 {
        let data: Vec<u8> = (0..random(40)).map(|_| some[random(8)]).collect();
        let wanted: Vec<Option<u8>> = (0..1 + random(3)).map(|_| if random(5) == 0 { None } else { Some(some[random(8)]) }).collect();
        let text: Vec<String> = wanted.iter().map(|byte| byte.map_or("??".into(), |byte| format!("{byte:02x}"))).collect();
        let regex = Regex::bytes(&text.join([" ", ""][random(2)])).unwrap();
        let (mut search, mut at) = (Search::new(&regex), 0);
        let matches = |at: usize| at + wanted.len() <= data.len() && wanted.iter().zip(&data[at..]).all(|(want, byte)| want.is_none_or(|want| want == *byte));
        loop {
            let next = (at..data.len()).find(|&at| matches(at)).map(|at| (at, at + wanted.len()));
            assert_eq!(search.find_in(&&data[..], at, &mut || false), Ok(next), "{text:?} in {data:?} from {at}");
            let Some((_, end)) = next else { break };
            (at, found) = (end, found + 1);
        }
    }
    assert!(found > 10_000, "{found}");
}
