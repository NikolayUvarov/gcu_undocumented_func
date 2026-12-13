//! The directory lent to a program that asks for a file (260-APP-0185), chosen alike by the shell and `wm`: a
//! directory named is lent as itself, a file or a name not there yet the directory it lies in, nothing wider; and the
//! arguments the program gets, which name the directory lent as the program reads them.

/// The directory to lend for `rest`, the program's first argument within its volume: the directory itself when it
/// ends in `/` (there or not, never its parent) or when `is_dir` finds one by that name; else the one it lies in.
pub fn lent_dir<'a>(rest: &'a str, is_dir: impl FnOnce(&str) -> bool) -> &'a str {
    let name = rest.trim_end_matches('/');
    if name.len() < rest.len() || name.is_empty() || is_dir(name) { name } else { name.rfind('/').map_or("", |i| &name[..i]) }
}

/// The arguments the program gets: as typed, but a directory named without `/` at its end and lent as itself (`dir`,
/// from `lent_dir`) gets one, since such a program takes its client's root from its first argument, the argument itself
/// when it ends in `/` and else the directory it lies in (agent, edit, fsstep, download, effector). None: as typed.
pub fn passed(args: &str, rest: &str, dir: &str) -> Option<alloc::string::String> {
    let name = rest.trim_end_matches('/');
    if name.is_empty() || name.len() < rest.len() || dir != name { return None; }
    let start = args.len() - args.trim_start().len();
    let end = start + args[start..].find(char::is_whitespace).unwrap_or(args.len() - start);
    Some(alloc::format!("{}/{}", &args[..end], &args[end..]))
}
