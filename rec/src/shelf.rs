//! The recordings a user keeps (269-APP-0271): the names they give, and the trash, a directory beside the recordings
//! whose files are named by the day they were thrown away on. No system calls: tests/rec_host.rs.
use crate::names;
use alloc::format;
use alloc::string::String;

/// The trash, in the directory of the recordings.
pub const TRASH: &str = "trash";
/// The days a recording stays there.
pub const DAYS: u32 = 30;
/// The longest name given, in characters.
pub const LONGEST: usize = 60;

/// The name in the trash of `name`, thrown away on `date`; with no clock it has none, and stays until it is removed.
pub fn thrown(date: Option<(u32, u32, u32)>, name: &str) -> String {
    let (year, month, day) = date.unwrap_or_default();
    format!("{:04}-{:02}-{:02} {}", year, month, day, name)
}

/// The day a file of the trash was thrown away on, and the name it had. None: `rec` did not put it there.
pub fn whence(name: &str) -> Option<((u32, u32, u32), &str)> {
    let (date, was) = (name.get(..10)?, name.get(10..)?.strip_prefix(' ')?);
    let mut parts = date.split('-').map(|part| part.bytes().all(|b| b.is_ascii_digit()).then(|| part.parse().ok()).flatten());
    let date = (parts.next()??, parts.next()??, parts.next()??);
    (parts.next().is_none() && names::split(was).is_some()).then_some((date, was))
}

/// The days it still stays, `today` and the day it was thrown away on counted from the same one; 0: its time is over.
/// None: there is no telling, as a clock was missing, or shows a day before that one.
pub fn stays(thrown: Option<u32>, today: Option<u32>) -> Option<u32> { Some(DAYS.saturating_sub(today?.checked_sub(thrown?)?)) }

/// The file name, ending with `kind`, for what the user typed as a recording's new one, or why it cannot be one.
pub fn title(typed: &str, kind: &str) -> Result<String, &'static str> {
    let name = typed.trim();
    let name = name.strip_suffix(kind).unwrap_or(name).trim_end_matches([' ', '.']);
    if name.is_empty() { return Err("a recording needs a name"); }
    if name.chars().count() > LONGEST { return Err("the name is too long"); }
    if name.starts_with('.') || name.chars().any(|c| c.is_control() || "\\/:*?\"<>|".contains(c)) { return Err("a name has none of \\ / : * ? \" < > | and does not begin with a dot"); }
    Ok(format!("{}{}", name, kind))
}

/// `name`, or the first of `name (2)`, `name (3)`, … that is not taken.
pub fn free(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) { return String::from(name); }
    let (stem, kind) = names::split(name).unwrap_or((name, ""));
    (2..).map(|n| format!("{} ({}){}", stem, n, kind)).find(|name| !taken(name)).unwrap_or_default()
}
