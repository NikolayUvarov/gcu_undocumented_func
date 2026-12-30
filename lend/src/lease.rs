// lend's parts that need no system (205-APP-0195): its roles, the messages of the pair, and the pages' contents.

pub const USAGE: &str = "lend — memory lent between two programs, end to end: the owner lends pages read-only, the borrower reads them, the owner takes them back, and then ends with them lent.\n\
Usage: lend [--hold SECONDS]  (1 to 600, default 30: how long the owner waits once its second lease is held)\n\
It starts its borrower itself (`lend --borrow`, with the owner's endpoint). The owner's lines are its own; the borrower's\n\
are in its log (`logs PID`), as it outlives the owner by 60 s to say what it kept.";

/// The pages lent: 16 of 4 KiB.
pub const BYTES: usize = 64 * 1024;
/// The counter, at the start of the pages; the pattern follows it.
pub const COUNTER: usize = 8;
pub const DEFAULT_HOLD_S: u32 = 30;
pub const MAX_HOLD_S: u32 = 600;
/// How long the borrower stays after its owner ended, so its log can be read.
pub const LINGER_S: u32 = 60;
/// How long the borrower waits for the kernel to take back what an ended owner lent.
pub const REVOKED_WITHIN_MS: usize = 5000;

// The borrower's calls.
pub const ASK: usize = 1; // lend me the pages
pub const READ: usize = 2; // I read this counter and checked the pattern (`report`)
pub const SAW: usize = 3; // I see the counter you wrote
pub const HOLDING: usize = 4; // I hold the second lease
pub const ALIVE: usize = 5; // are you there?
// The owner's replies.
pub const LENT: usize = 11;
pub const WRITTEN: usize = 12;
pub const TAKEN: usize = 13;
pub const HELD: usize = 14;
pub const HERE: usize = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role { Owner { hold_s: u32 }, Borrower }

/// The role from the whole argument text.
pub fn role(args: &str) -> Result<Role, &'static str> {
    let words: [Option<&str>; 3] = { let mut w = args.split_whitespace(); [w.next(), w.next(), w.next()] };
    match words {
        [None, ..] => Ok(Role::Owner { hold_s: DEFAULT_HOLD_S }),
        [Some("--borrow"), None, _] => Ok(Role::Borrower),
        [Some("--hold"), Some(seconds), None] => match seconds.parse::<u32>() {
            Ok(s) if (1..=MAX_HOLD_S).contains(&s) => Ok(Role::Owner { hold_s: s }),
            _ => Err("lend: --hold takes 1 to 600 seconds"),
        },
        _ => Err("lend: lend [--hold SECONDS]"),
    }
}

/// The byte at `at` of the pattern after the counter.
fn byte(at: usize) -> u8 { (at.wrapping_mul(31) as u8).wrapping_add(7) ^ (at >> 8) as u8 }

/// Fills `pages` with `counter` and the pattern.
pub fn fill(pages: &mut [u8], counter: u64) {
    set_counter(pages, counter);
    for (at, b) in pages.iter_mut().enumerate().skip(COUNTER) { *b = byte(at); }
}

pub fn counter(pages: &[u8]) -> u64 { u64::from_le_bytes(pages[..COUNTER].try_into().unwrap_or([0; 8])) }

pub fn set_counter(pages: &mut [u8], counter: u64) { pages[..COUNTER].copy_from_slice(&counter.to_le_bytes()); }

/// Whether the pattern after the counter is intact.
pub fn pattern_ok(pages: &[u8]) -> bool { pages.len() > COUNTER && pages.iter().enumerate().skip(COUNTER).all(|(at, &b)| b == byte(at)) }

/// Whether every byte reads zero: what a revoked lease leaves its borrower (ABI 17, 000-KRN-0152).
pub fn zeros(pages: &[u8]) -> bool { pages.iter().all(|&b| b == 0) }

/// The READ call's word: the counter, and whether the pattern was intact.
pub fn report(counter: u64, ok: bool) -> usize { (counter as u32 as usize) | (ok as usize) << 32 }

pub fn reported(word: usize) -> (u64, bool) { (word as u32 as u64, word >> 32 & 1 == 1) }

/// What the borrower's range reads as, for its lines.
pub fn reads(pages: &[u8]) -> &'static str {
    if zeros(pages) { "ZEROS" } else if pattern_ok(pages) { "THE OWNER'S BYTES" } else { "OTHER BYTES" }
}
