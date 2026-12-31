//! `run PATH.mapp [OPTIONS] [-- ARGUMENTS]` (105000-APP-0370): a portable package (docs/mvm) is run by `mindvm`, which
//! gets what the line names and not what it could ask for: the package's own directory to read when the line names no
//! other file, the block store only after `--store`, and never the network, of which `mindvm` gives a package nothing.
//! No system calls: tests/shell_host.rs.
use alloc::format;
use alloc::string::String;

/// What a package of any version begins with (docs/mvm, `.mapp` v1); which versions run is `mindvm`'s to say.
pub const MAGIC: &[u8; 9] = b"MIND-APP\0";

/// The line for `mindvm`, and what it is lent.
#[derive(Debug, PartialEq, Eq)]
pub struct Launch {
    pub args: String,
    /// The package, as a full path.
    pub path: String,
    /// Only the package's directory is lent, to read; else the shell's own files, for the paths that the line names.
    pub alone: bool,
    pub store: bool,
}

/// Whether `word` names a package.
pub fn named(word: &[u8]) -> bool { word.len() > 5 && word[word.len() - 5..].eq_ignore_ascii_case(b".mapp") && !word[..word.len() - 5].ends_with(b"/") }

/// `mindvm`'s line for the package `path` and the `words` after it, the paths among them made full by `full`.
pub fn launch(path: &str, words: &str, full: impl Fn(&str) -> String) -> Launch {
    let (mut rest, mut alone, mut store) = (String::new(), true, false);
    let mut words = words.split_whitespace();
    while let Some(word) = words.next() {
        rest.push(' ');
        rest.push_str(word);
        match word {
            "--" => { for word in words.by_ref() { rest.push(' '); rest.push_str(word); } }
            "--dir" => if let Some(named) = words.next() {
                alone = false;
                rest.push(' ');
                match named.split_once('=') {
                    Some((alias, dir)) => {
                        let (dir, mode) = [":ro", ":rw"].iter().find_map(|m| dir.strip_suffix(m).map(|d| (d, *m))).unwrap_or((dir, ""));
                        rest.push_str(&format!("{}={}{}", alias, if dir.is_empty() { String::new() } else { full(dir) }, mode));
                    }
                    None => rest.push_str(named), // `mindvm` says what is wrong with it
                }
            },
            // Files that `mindvm` itself writes.
            "--ppm" | "--aot-cache" => if let Some(file) = words.next() { alone = false; rest.push(' '); rest.push_str(&full(file)); },
            "--store" | "--fuel" | "--mem-pages" | "--pubkey" | "--build-key" | "--aot-build-key" => {
                store |= word == "--store";
                if let Some(value) = words.next() { rest.push(' '); rest.push_str(value); }
            }
            _ => {}
        }
    }
    // A client of one directory has it as its root: the package is a name there.
    let volume = path.find(':').filter(|&at| !path[..at].contains('/')).map_or("", |at| &path[..=at]);
    let named = if alone { format!("{}{}", volume, path.rsplit(['/', ':']).next().unwrap_or(path)) } else { String::from(path) };
    Launch { args: format!("run {}{}", named, rest), path: String::from(path), alone, store }
}

impl Launch {
    /// For the system log: what was lent.
    pub fn lent(&self) -> String {
        format!("RUNS IN MINDVM WITH {}, {} BLOCK STORE AND NO NETWORK", if self.alone { "ITS OWN DIRECTORY TO READ" } else { "THE USER'S FILES FOR WHAT THE LINE NAMES" },
                if self.store { "THE" } else { "NO" })
    }
}

/// Whether a program with the shell's commands (`fm`) may ask for `args` of `run`: a package by its file, and `--tui`.
pub fn from_program(args: &str) -> bool {
    let mut words = args.split_whitespace();
    words.next().is_some_and(|w| named(w.as_bytes()) && !w.starts_with('-')) && matches!((words.next(), words.next()), (None, _) | (Some("--tui"), None))
}
