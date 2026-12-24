//! `grep [-i] [-w] [-F] [-n] [-r] [-l] [-c] pattern [path...]`: lines that match a regular expression (`mind::regex`,
//! `edit`'s own; 257-APP-0287), or a text as it is with `-F`. Files are read in blocks of `BLOCK` bytes; a longer line is
//! searched in pieces of that size. A file with a NUL byte in its first block is binary: its lines are not printed.
use crate::find::{self, Tree};
use crate::regex::{self, Regex, Search};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const BLOCK: usize = 64 << 10;

pub const USAGE: &str = "USAGE: GREP [-i] [-w] [-F] [-n] [-r] [-l] [-c] PATTERN [PATH...]  (. [a-z] \\d \\w \\s ^ $ \\b * + ? {2,3} ( | ); \"TWO WORDS\" IN QUOTES";

#[derive(Clone, Debug)]
pub struct Options {
    pub regex: Regex,
    pub ignore_case: bool,
    pub numbers: bool,
    pub recursive: bool,
    pub names_only: bool,
    pub count: bool,
    pub paths: Vec<String>,
}

/// The arguments: parted by spaces, but for those in double quotes, where `""` is a quote itself. A text begun with a
/// quote is never an option.
fn arguments(args: &str) -> Result<Vec<(String, bool)>, String> {
    let (mut out, mut rest) = (Vec::new(), args.trim_start());
    while !rest.is_empty() {
        let mut word = String::new();
        let quoted = rest.starts_with('"');
        if quoted {
            loop {
                let end = rest[1..].find('"').ok_or_else(|| String::from("GREP: A \" WITHOUT ITS SECOND ONE"))? + 1;
                word.push_str(&rest[1..end]);
                rest = &rest[end + 1..];
                if !rest.starts_with('"') { break; }
                word.push('"');
            }
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            word.push_str(&rest[..end]);
            rest = &rest[end..];
        }
        out.push((word, quoted));
        rest = rest.trim_start();
    }
    Ok(out)
}

pub fn parse(args: &str) -> Result<Options, String> {
    let (mut ignore_case, mut whole_words, mut plain, mut numbers, mut recursive, mut names_only, mut count) = (false, false, false, false, false, false, false);
    let mut words = arguments(args)?.into_iter().peekable();
    while let Some((word, _)) = words.next_if(|(word, quoted)| !quoted && word.len() > 1 && word.starts_with('-')) {
        for flag in word[1..].chars() {
            match flag { 'i' => ignore_case = true, 'w' => whole_words = true, 'F' => plain = true, 'n' => numbers = true, 'r' | 'R' => recursive = true, 'l' => names_only = true, 'c' => count = true,
                         _ => return Err(format!("GREP: UNKNOWN OPTION -{}\n{}", flag, USAGE)) }
        }
    }
    let (text, _) = words.next().ok_or_else(|| String::from(USAGE))?;
    let how = regex::Options { ignore_case, whole_words };
    let regex = if plain { Regex::literal(&text, how) } else { Regex::new(&text, how) }.map_err(|error| format!("GREP: BAD PATTERN AT CHARACTER {}: {}", error.at + 1, error.why))?;
    let mut paths: Vec<String> = words.map(|(path, _)| find::normalize(&path)).collect();
    // Without a path: -r the boot disk, else the text input (`ps | grep wm`, 000-APP-0074), which the program checks.
    if paths.is_empty() && recursive { paths.push(String::new()); }
    Ok(Options { regex, ignore_case, numbers, recursive, names_only, count, paths })
}

/// What scanning one file found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scan { pub lines: usize, pub matched: usize, pub binary: bool }

// Where the line that has `at` begins, and where it ends without its LF.
fn line_at(text: &[u8], at: usize) -> (usize, usize) {
    (text[..at].iter().rposition(|&b| b == b'\n').map_or(0, |lf| lf + 1), text[at..].iter().position(|&b| b == b'\n').map_or(text.len(), |lf| at + lf))
}

/// The matching lines of `text`, which begins with a line: `hit` gets each, and how many lines are before it.
fn lines(search: &mut Search, text: &[u8], hit: &mut dyn FnMut(usize, &[u8])) {
    let (mut at, mut counted, mut before) = (0, 0, 0);
    // The end of the text after its last LF is no line.
    while at < text.len() {
        let Ok(Some((from, to))) = search.find(text, at, &mut || false) else { return };
        if from == text.len() && text.ends_with(b"\n") { return; }
        let (start, end) = line_at(text, from);
        let line = &text[start..end];
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        // An expression with \n may have matched over the line's end: then the line alone has to match.
        if to <= start + line.len() || matches!(search.find(line, 0, &mut || false), Ok(Some(_))) {
            before += text[counted..start].iter().filter(|&&b| b == b'\n').count();
            counted = start;
            hit(before, line);
        }
        at = end + 1;
    }
}

/// Scans a stream (`read` fills a buffer and returns the bytes read, 0 at the end): `hit` gets each matching line with
/// its number (from 1). A NUL byte in what is read first makes the stream binary: its lines are counted, not passed on.
pub fn scan(read: &mut dyn FnMut(&mut [u8]) -> Result<usize, String>, regex: &Regex, hit: &mut dyn FnMut(usize, &str)) -> Result<Scan, String> {
    let mut search = Search::new(regex);
    let mut block = alloc::vec![0u8; BLOCK];
    let mut result = Scan::default();
    // What is held of a line not read to its end; whether pieces of that line were searched already, and one of them matched.
    let (mut held, mut first, mut pieces, mut known) = (0, true, false, false);
    loop {
        let got = read(&mut block[held..])?.min(BLOCK - held);
        if first { result.binary = block[..got].contains(&0); first = false; }
        let have = held + got;
        // Whole lines, or a piece of one that fills the block, cut between characters; at the end, all there is.
        let whole = block[held..have].iter().rposition(|&b| b == b'\n').map(|lf| held + lf + 1);
        let cut = match whole { Some(cut) => cut, None if got == 0 => have, None if have == BLOCK => between(&block), None => { held = have; continue } };
        let text = &block[..cut];
        lines(&mut search, text, &mut |before, line| {
            // Another piece of a line that is counted already.
            if before == 0 && known { return; }
            result.matched += 1;
            if !result.binary { hit(result.lines + before + 1, &String::from_utf8_lossy(line)); }
            if whole.is_none() { known = true; }
        });
        if whole.is_some() { result.lines += text.iter().filter(|&&b| b == b'\n').count(); (pieces, known) = (false, false); } else { pieces |= cut > 0; }
        if got == 0 { result.lines += pieces as usize; return Ok(result); }
        block.copy_within(cut..have, 0);
        held = have - cut;
    }
}

// The end of `text` without a character that may go on after it.
fn between(text: &[u8]) -> usize {
    let lead = text.iter().rev().take(4).position(|&b| b & 0xC0 != 0x80).map_or(text.len(), |back| text.len() - 1 - back);
    if lead < text.len() && text[lead] >= 0xC0 { lead } else { text.len() }
}

/// The files to scan: the given paths, and with `-r` the files below the directories among them (in `find`'s order).
pub fn files(tree: &mut dyn Tree, options: &Options, failed: &mut dyn FnMut(&str, &str)) -> Vec<String> {
    let mut out = Vec::new();
    for path in &options.paths {
        let is_dir = path.is_empty() || path.ends_with(':') || tree.list(path).is_ok();
        if is_dir {
            if !options.recursive { failed(path, "IS A DIRECTORY (USE -R)"); continue; }
            let walk = find::Options { root: path.clone(), dirs: Some(false), ..find::Options::default() };
            find::walk(tree, &walk, &mut |file, _| out.push(String::from(file)), failed);
        } else {
            out.push(path.clone());
        }
    }
    out
}

/// One output line: the path (when several files are searched), the line number (`-n`) and the text.
pub fn line(options: &Options, several: bool, path: &str, number: usize, text: &str) -> String {
    let mut out = String::new();
    if several { out.push_str(path); out.push(':'); }
    if options.numbers { out.push_str(&format!("{}:", number)); }
    out.push_str(text);
    out
}
