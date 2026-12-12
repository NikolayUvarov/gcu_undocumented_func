//! The Effector services' private state on a live boot (205-EFF-0042, with 205-KRN-0353).

/// On a live boot `init` keeps the two private directories on the RAM disk, open to each badge alone, and gives each
/// service the word `state=` naming its own (205-KRN-0353): these are the only places it names. That state is gone at
/// the next boot.
pub const LIVE_SESSION_DIR: &str = "ram:system/effector";
pub const LIVE_GATEWAY_DIR: &str = "ram:system/effector_gw";

/// A service's `state=` word (205-EFF-0042): None for another word; the directory when it is `live`, the one a live
/// boot gives that service; the word itself, refused, for any other place.
pub fn state_word<'a>(word: &'a str, live: &str) -> Option<Result<&'a str, &'a str>> {
    let path = word.strip_prefix("state=")?;
    Some(if path == live { Ok(path) } else { Err(word) })
}
