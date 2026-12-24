//! Host tests of `find` and `grep` (search/src) and of the shared patterns (libmind/src/pattern.rs): masks, simple
//! regular expressions with case folding, the walk over a tree in memory, the lines that match an expression.
#![allow(dead_code)]
extern crate alloc;
#[path = "../libmind/src/mask.rs"]
mod mask;
#[path = "../libmind/src/pattern.rs"]
mod pattern;
#[path = "../libmind/src/regex.rs"]
mod regex;
#[path = "../search/src/find.rs"]
mod find;
#[path = "../search/src/grep.rs"]
mod grep;

use find::{Item, Size, Tree};
use pattern::{Pattern, PatternError};
use std::collections::BTreeMap;

fn re(text: &str, fold: bool) -> Pattern { Pattern::new(text, fold).unwrap() }

#[test]
fn masks() {
    assert!(pattern::matches("*.txt", "Notes.TXT"));
    assert!(pattern::matches("*.rs, *.toml", "Cargo.toml"));
    assert!(pattern::matches("*.*", "README"));
    assert!(pattern::matches("з?метки*", "Заметки.txt"), "Cyrillic folds case");
    assert!(!pattern::matches("*.txt", "notes.md"));
}

#[test]
fn masks_without_allocation() {
    // mind::mask works on characters with byte offsets (the shell, which has no heap, uses it for `list a*`).
    assert!(mask::glob("a*", "app2") && mask::glob("A*", "app") && !mask::glob("a*", "beep"));
    assert!(mask::glob("*mon*", "sysmon") && mask::glob("*", "") && !mask::glob("?", ""));
    assert!(mask::glob("f?", "fm") && !mask::glob("f?", "fsck") && mask::glob("f*k", "fsck"));
    assert!(mask::glob("*ки", "заметки") && mask::glob("?а*", "Заметки") && !mask::glob("*ки?", "заметки"));
    assert!(mask::glob("*a*b", "xaab") && mask::glob("**", "anything") && !mask::glob("a*b", "acbc"));
    assert!(mask::matches("x* a*", "app") && !mask::matches("x*, y*", "app"));
}

#[test]
fn regular_expressions() {
    assert!(re("hello", false).is_match("say hello world"));
    assert!(!re("Hello", false).is_match("say hello"));
    assert!(re("Hello", true).is_match("say hello"));
    assert!(re("ПРИВЕТ", true).is_match("— привет, мир"), "Cyrillic folds case");
    assert!(re("^say", false).is_match("say it") && !re("^say", false).is_match("I say"));
    assert!(re("end$", false).is_match("the end") && !re("end$", false).is_match("ends"));
    assert!(re("h.llo", false).is_match("hallo") && re("ab*c", false).is_match("ac") && re("ab*c", false).is_match("abbbc"));
    assert!(re("[0-9][0-9]*", false).is_match("issue 080") && !re("^[0-9]", false).is_match("issue"));
    assert!(re("[^a-z]", false).is_match("abc1") && !re("^[^a-z]*$", false).is_match("abc"));
    assert!(re("a\\.b", false).is_match("a.b") && !re("a\\.b", false).is_match("axb"));
    assert!(re("^$", false).is_match("") && !re("^$", false).is_match("x"));
    assert!(re(".*", false).is_match(""));
    assert_eq!(Pattern::new("[abc", false).unwrap_err(), PatternError::UnclosedClass);
    assert_eq!(Pattern::new("*a", false).unwrap_err(), PatternError::NothingToRepeat);
    assert_eq!(Pattern::new("a\\", false).unwrap_err(), PatternError::TrailingBackslash);
}

/// A tree in memory: directory path -> entries.
struct Memory(BTreeMap<String, Vec<Item>>);

impl Tree for Memory {
    fn list(&mut self, path: &str) -> Result<Vec<Item>, String> { self.0.get(path).cloned().ok_or_else(|| String::from("NOT FOUND")) }
}

fn item(name: &str, dir: bool, size: u64) -> Item { Item { name: name.into(), dir, size } }

fn disk() -> Memory {
    let mut tree = BTreeMap::new();
    tree.insert(String::from("ram:"), vec![item("notes.txt", false, 300), item("docs", true, 0), item("Заметки.TXT", false, 5000), item(".", true, 0)]);
    tree.insert(String::from("ram:docs"), vec![item("b.md", false, 10), item("a.txt", false, 2048), item("old", true, 0), item("..", true, 0)]);
    tree.insert(String::from("ram:docs/old"), vec![item("c.txt", false, 1)]);
    tree.insert(String::new(), vec![item("kernel.elf", false, 900_000), item("EFI", true, 0)]);
    tree.insert(String::from("EFI"), vec![]);
    Memory(tree)
}

fn find(args: &str) -> (Vec<String>, Vec<String>) {
    let options = find::parse(args).unwrap();
    let (mut found, mut failed) = (Vec::new(), Vec::new());
    find::walk(&mut disk(), &options, &mut |path, _| found.push(path.to_string()), &mut |path, error| failed.push(format!("{}: {}", path, error)));
    (found, failed)
}

#[test]
fn find_walks_in_order_with_filters() {
    let (all, failed) = find("ram:");
    assert_eq!(all, ["ram:docs", "ram:docs/a.txt", "ram:docs/b.md", "ram:docs/old", "ram:docs/old/c.txt", "ram:notes.txt", "ram:Заметки.TXT"]);
    assert!(failed.is_empty());
    assert_eq!(find("ram: -name *.txt").0, ["ram:docs/a.txt", "ram:docs/old/c.txt", "ram:notes.txt", "ram:Заметки.TXT"]);
    assert_eq!(find("ram: -type d").0, ["ram:docs", "ram:docs/old"]);
    assert_eq!(find("ram: -size +1k").0, ["ram:docs/a.txt", "ram:Заметки.TXT"]);
    assert_eq!(find("ram: -size -100 -type f").0, ["ram:docs/b.md", "ram:docs/old/c.txt"]);
    assert_eq!(find("A: -name *.elf").0, ["kernel.elf"], "A: is the boot disk's root");
    assert_eq!(find("").0, ["EFI", "kernel.elf"]);
    let (none, failed) = find("ram:missing");
    assert!(none.is_empty() && failed == ["ram:missing: NOT FOUND"], "{:?}", failed);
    assert_eq!(find::parse("-size +2M").unwrap().size, Some(Size::Larger(2 << 20)));
    assert!(find::parse("-type x").is_err() && find::parse("-bogus").is_err() && find::parse("a b").is_err());
    assert_eq!(find::join("ram:", "a"), "ram:a");
    assert_eq!(find::join("ram:docs", "a"), "ram:docs/a");
    assert_eq!(find::join("", "a"), "a");
}

// What grep prints of `data` with `args`, read `part` bytes at a time.
fn grepped(args: &str, data: &[u8], part: usize) -> (Vec<String>, grep::Scan) {
    let options = grep::parse(args).unwrap();
    let (mut at, mut hits) = (0, Vec::new());
    let mut read = |buffer: &mut [u8]| { let n = buffer.len().min(data.len() - at).min(part); buffer[..n].copy_from_slice(&data[at..at + n]); at += n; Ok(n) };
    let scan = grep::scan(&mut read, &options.regex, &mut |n, line| hits.push(grep::line(&options, false, "ram:t.txt", n, line))).unwrap();
    (hits, scan)
}

#[test]
fn grep_scans_lines() {
    let text = "first line\r\nПривет, мир\nsecond line\nno newline at the end: line".as_bytes();
    for part in [1, 7, 4096] {
        let (hits, scan) = grepped("-in LINE", text, part);
        assert_eq!(hits, ["1:first line", "3:second line", "4:no newline at the end: line"], "{} bytes at a time split lines and characters", part);
        assert_eq!(scan, grep::Scan { lines: 4, matched: 3, binary: false });
    }
    assert!(grepped("привет", text, 7).0.is_empty(), "without -i the case must match");
    assert_eq!(grepped("-i привет", text, 7).0, ["Привет, мир"]);
    let options = grep::parse("x").unwrap();
    assert_eq!(grep::line(&options, true, "ram:t.txt", 3, "text"), "ram:t.txt:text");
    // Binary: counted, not printed.
    let (hits, scan) = grepped("line", b"ELF\0 line one\nline two", 7);
    assert_eq!((scan.binary, scan.matched, hits.len()), (true, 2, 0));
    // Every line, the empty ones as well, but not what is after the last line's end.
    assert_eq!(grepped("-n ^", b"a\n\r\n\nb\n", 3).0, ["1:a", "2:", "3:", "4:b"]);
    assert_eq!(grepped("-n ^$", b"a\n\r\n\nb\n", 3).0, ["2:", "3:"]);
    assert_eq!(grepped("-c $", b"", 3).1, grep::Scan::default());
    // An end of a line in the expression matches in no line.
    assert_eq!(grepped(r"a\nb", b"a\nb\n", 9).0.len(), 0);
    assert_eq!(grepped(r"-n b\n?", b"a\nb\nb", 9).0, ["2:b", "3:b"]);
    assert_eq!(grepped(r"-n [^a]$", b"a\r\nab\r\n", 9).0, ["2:ab"], "CR LF is an end, not a character");
}

#[test]
fn grep_cuts_lines_longer_than_a_block() {
    // One line: numbered and counted once, though it is searched in pieces cut between characters.
    let long = format!("one\n{}needle{}needle\nneedle\n", "ж".repeat(grep::BLOCK), "x".repeat(grep::BLOCK));
    for part in [777, usize::MAX] {
        let (hits, scan) = grepped("-n needle", long.as_bytes(), part);
        assert_eq!((scan.lines, scan.matched, hits.len()), (3, 2, 2));
        assert!(hits[0].starts_with("2:ж") && hits[1] == "3:needle" && !hits[0].contains('\u{FFFD}'));
        let (_, scan) = grepped("-c [^жxnedl]", long.as_bytes(), part);
        assert_eq!((scan.lines, scan.matched), (3, 1), "no broken character is found in it");
        assert_eq!(grepped("-c needle", long.trim_end().trim_end_matches("\nneedle").as_bytes(), part).1, grep::Scan { lines: 2, matched: 1, binary: false }, "and at the end of the file");
    }
}

#[test]
fn grep_against_lines_one_by_one() {
    let mut seed = 257_0287u64;
    let mut random = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 20) as usize % n };
    let how = |ignore_case, whole_words| regex::Options { ignore_case, whole_words };
    for _ in 0..4000 {
        let text: String = (0..random(40)).map(|_| ["a", "b", "B", "ж", "\n", "\r\n", " ", "_"][random(8)]).collect();
        let pattern: String = (0..1 + random(3)).map(|_| ["a", "b*", "[^a]", "^", "$", r"\w+", r"\s", "ж|b", r"\n", ".", r"\b"][random(11)]).collect();
        let (fold, words) = (random(2) == 0, random(2) == 0);
        let (hits, scan) = grepped(&format!("-n{}{} {}", if fold { "i" } else { "" }, if words { "w" } else { "" }, pattern), text.as_bytes(), 1 + random(9));
        let regex = regex::Regex::new(&pattern, how(fold, words)).unwrap();
        let mut lines: Vec<&str> = text.split('\n').collect();
        if lines.last() == Some(&"") { lines.pop(); }
        let expected: Vec<String> = lines.iter().map(|line| line.strip_suffix('\r').unwrap_or(line)).enumerate()
            .filter(|(_, line)| regex::Search::new(&regex).find(line.as_bytes(), 0, &mut || false).unwrap().is_some()).map(|(n, line)| format!("{}:{}", n + 1, line)).collect();
        assert_eq!(hits, expected, "{:?} in {:?}", pattern, text);
        assert_eq!((scan.lines, scan.matched), (lines.len(), expected.len()));
    }
}

#[test]
fn grep_patterns_and_quotes() {
    let text = "let x = f(1);\nlet y = g(2) + 1;\nletter\nfound \"it\"\n".as_bytes();
    let found = |args: &str| grepped(args, text, 9).0;
    assert_eq!(found(r"-n (x|y)$|r(\s|$) a.txt"), ["3:letter"]);
    assert_eq!(found(r"-n (x|y)\s=\s\w\(\d\)"), ["1:let x = f(1);", "2:let y = g(2) + 1;"]);
    assert_eq!(found(r"-n t{2}"), ["3:letter"]);
    assert_eq!(found("-nw let"), ["1:let x = f(1);", "2:let y = g(2) + 1;"]);
    assert_eq!(found("-nF f(1)"), ["1:let x = f(1);"]);
    assert_eq!(found("-nF \") + 1;\""), ["2:let y = g(2) + 1;"]);
    assert_eq!(found("\"let y\" a.txt"), ["let y = g(2) + 1;"]);
    assert_eq!(found("\"\"\"it\"\"\""), ["found \"it\""], "a quote doubled within them");
    assert_eq!(found(r#"\"it"#), ["found \"it\""], "or after a sign of its own");
    assert_eq!(grep::parse("\"-n\" \"ram:my notes.txt\" b").unwrap().paths, ["ram:my notes.txt", "b"], "in quotes it is no option");
    assert_eq!(grep::parse("\"a b").unwrap_err(), "GREP: A \" WITHOUT ITS SECOND ONE");
    assert_eq!(grep::parse("x(a").unwrap_err(), "GREP: BAD PATTERN AT CHARACTER 2: a ( without its )");
    assert!(grep::parse("-F x(a").is_ok());
}

#[test]
fn grep_options_and_files() {
    assert!(grep::parse("pattern").unwrap().paths.is_empty(), "no path: the text input (000-APP-0074)");
    assert!(grep::parse("-x a b").is_err());
    let options = grep::parse("-rl txt ram:docs").unwrap();
    assert!(options.recursive && options.names_only && !options.numbers);
    let mut failed = Vec::new();
    assert_eq!(grep::files(&mut disk(), &options, &mut |p, e| failed.push(format!("{}: {}", p, e))), ["ram:docs/a.txt", "ram:docs/b.md", "ram:docs/old/c.txt"]);
    let options = grep::parse("x ram:docs ram:notes.txt").unwrap();
    assert_eq!(grep::files(&mut disk(), &options, &mut |p, e| failed.push(format!("{}: {}", p, e))), ["ram:notes.txt"]);
    assert_eq!(failed, ["ram:docs: IS A DIRECTORY (USE -R)"]);
    assert_eq!(grep::parse("-r x").unwrap().paths, [""], "-r alone searches the boot disk");
}
