#![no_std]
#![no_main]
// grep: lines of text files that match a regular expression (search::grep), a console program reading through
// the application's read-only file client. It exits with 0 when a line matched, 1 when none did, 2 on an error (as
// POSIX grep; issue 166), so a script can tell them apart.
extern crate alloc;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use search::find::{Item, Tree};
use search::grep;

mind::request!(REQUEST_CONSOLE);

struct Fs;

impl Tree for Fs {
    fn list(&mut self, path: &str) -> Result<Vec<Item>, String> {
        let mut items = Vec::new();
        mind::fs::list(path, |e| items.push(Item { name: String::from(e.name_str()), dir: e.is_dir, size: e.size as u64 })).map_err(|error| format!("{:?}", error).to_uppercase())?;
        Ok(items)
    }
}

mind::entry!(main);
fn main(_info: &'static mind::BootInfo) {
    mind::about!("grep — prints the lines of text files that match a regular expression.\nUsage: grep [-i] [-w] [-F] [-n] [-r] [-l] [-c] pattern [path...]\nIn a pattern: . [a-z] [^a-z] \\d \\w \\s ^ $ \\b * + ? {2,3} ( ) | and \\ before a sign meant as itself; a pattern or path with spaces in \"quotes\".\n-i ignore case, -w whole words, -F the pattern as it is, -n line numbers, -r into directories, -l file names only, -c counts only.\nWithout a path it reads its text input: ps | grep wm.");
    let options = match grep::parse(mind::process::args_str()) { Ok(options) => options, Err(usage) => { mind::println!("{}", usage); mind::process::exit_with(2) } };
    // No path: the lines of the text input the shell gave it (`|`, 000-APP-0074); without one, the usage.
    if options.paths.is_empty() {
        if !mind::io::has_input() { mind::println!("{}", grep::USAGE); mind::process::exit_with(2) }
        let mut read = |buffer: &mut [u8]| mind::io::read(buffer).map_err(|error| format!("{:?}", error));
        let quiet = options.names_only || options.count;
        let scan = grep::scan(&mut read, &options.regex, &mut |number, text| if !quiet { mind::println!("{}", grep::line(&options, false, "", number, text)); });
        let matched = match scan {
            Ok(scan) if options.count => { mind::println!("{}", scan.matched); scan.matched > 0 }
            Ok(scan) if scan.matched > 0 && options.names_only => { mind::println!("(THE INPUT)"); true }
            Ok(scan) => scan.matched > 0,
            Err(error) => { mind::println!("GREP: THE INPUT: {}", error); mind::process::exit_with(2) }
        };
        mind::process::exit_with(if matched { 0 } else { 1 });
    }
    let mut failed = false;
    let mut matched = false;
    let files = grep::files(&mut Fs, &options, &mut |path, error| { failed = true; mind::println!("GREP: {}: {}", path, error) });
    let several = files.len() > 1 || options.recursive;
    for path in &files {
        let mut file = match mind::fs::File::open(path) { Ok(file) => file, Err(error) => { failed = true; mind::println!("GREP: {}: {:?}", path, error); continue; } };
        let mut read = |buffer: &mut [u8]| file.read(buffer).map_err(|error| format!("{:?}", error));
        let quiet = options.names_only || options.count;
        let scan = grep::scan(&mut read, &options.regex, &mut |number, text| if !quiet { mind::println!("{}", grep::line(&options, several, path, number, text)); });
        if scan.as_ref().is_ok_and(|s| s.matched > 0) { matched = true; }
        match scan {
            Ok(scan) if options.count => mind::println!("{}{}", if several { format!("{}:", path) } else { String::new() }, scan.matched),
            Ok(scan) if scan.matched > 0 && options.names_only => mind::println!("{}", path),
            Ok(scan) if scan.matched > 0 && scan.binary => mind::println!("BINARY FILE {} MATCHES", path),
            Ok(_) => {}
            Err(error) => { failed = true; mind::println!("GREP: {}: {}", path, error) }
        }
    }
    mind::process::exit_with(if failed { 2 } else if matched { 0 } else { 1 });
}
