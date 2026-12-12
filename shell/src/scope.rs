//! The directory lent to a program that asks for a file (260-APP-0185), chosen alike by the shell and `wm`: a
//! directory named is lent as itself, a file or a name not there yet the directory it lies in, nothing wider.

/// The directory to lend for `rest`, the program's first argument within its volume: the directory itself when it
/// ends in `/` (there or not, never its parent) or when `is_dir` finds one by that name; else the one it lies in.
pub fn lent_dir<'a>(rest: &'a str, is_dir: impl FnOnce(&str) -> bool) -> &'a str {
    let name = rest.trim_end_matches('/');
    if name.len() < rest.len() || name.is_empty() || is_dir(name) { name } else { name.rfind('/').map_or("", |i| &name[..i]) }
}
