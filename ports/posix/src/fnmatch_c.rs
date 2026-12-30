//! POSIX `<fnmatch.h>` wildcard pattern matching (`*`, `?`, `[abc]`, `[a-z]`, `[!a-z]`/`[^a-z]`, `FNM_NOESCAPE`,
//! `FNM_PATHNAME`, `FNM_PERIOD`, `FNM_CASEFOLD`) (650-DEV-0005).

use core::ffi::{c_char, c_int};

pub const FNM_NOMATCH: c_int = 1;
pub const FNM_PATHNAME: c_int = 1 << 0;
pub const FNM_NOESCAPE: c_int = 1 << 1;
pub const FNM_PERIOD: c_int = 1 << 2;
pub const FNM_CASEFOLD: c_int = 1 << 4;

#[inline]
fn fold(b: u8, casefold: bool) -> u8 {
    if casefold { b.to_ascii_lowercase() } else { b }
}

fn match_bracket(pat: &[u8], ch: u8, noescape: bool, pathname: bool, casefold: bool) -> Option<(bool, usize)> {
    if pathname && ch == b'/' {
        // Bracket expression never matches '/' under FNM_PATHNAME, even if negated.
    }
    let mut i = 0usize;
    let negate = if i < pat.len() && (pat[i] == b'!' || pat[i] == b'^') {
        i += 1;
        true
    } else {
        false
    };

    let target = fold(ch, casefold);
    let mut matched = false;
    let mut first = true;

    while i < pat.len() {
        if pat[i] == b']' && !first {
            let ok = if pathname && ch == b'/' { false } else if negate { !matched } else { matched };
            return Some((ok, i + 1));
        }
        first = false;

        let mut c1 = pat[i];
        i += 1;
        if c1 == b'\\' && !noescape && i < pat.len() {
            c1 = pat[i];
            i += 1;
        }

        if i + 1 < pat.len() && pat[i] == b'-' && pat[i + 1] != b']' {
            i += 1; // skip '-'
            let mut c2 = pat[i];
            i += 1;
            if c2 == b'\\' && !noescape && i < pat.len() {
                c2 = pat[i];
                i += 1;
            }
            let lo = fold(c1, casefold);
            let hi = fold(c2, casefold);
            if lo <= target && target <= hi {
                matched = true;
            }
        } else if fold(c1, casefold) == target {
            matched = true;
        }
    }
    None
}

fn match_rec(pat: &[u8], s: &[u8], flags: c_int, at_leading_pos: bool, depth: usize) -> bool {
    if depth > 64 {
        return false;
    }
    let pathname = (flags & FNM_PATHNAME) != 0;
    let noescape = (flags & FNM_NOESCAPE) != 0;
    let period = (flags & FNM_PERIOD) != 0;
    let casefold = (flags & FNM_CASEFOLD) != 0;

    let mut pi = 0usize;
    let mut si = 0usize;
    let mut leading = at_leading_pos;

    while pi < pat.len() {
        let pc = pat[pi];
        match pc {
            b'*' => {
                while pi < pat.len() && pat[pi] == b'*' {
                    pi += 1;
                }
                if period && leading && si < s.len() && s[si] == b'.' {
                    return false;
                }
                if pi == pat.len() {
                    return !(pathname && s[si..].contains(&b'/'));
                }
                let mut try_si = si;
                loop {
                    let next_lead = pathname && try_si > 0 && s[try_si - 1] == b'/';
                    if match_rec(&pat[pi..], &s[try_si..], flags, next_lead, depth + 1) {
                        return true;
                    }
                    if try_si >= s.len() || (pathname && s[try_si] == b'/') {
                        break;
                    }
                    try_si += 1;
                }
                return false;
            }
            b'?' => {
                if si >= s.len() {
                    return false;
                }
                if pathname && s[si] == b'/' {
                    return false;
                }
                if period && leading && s[si] == b'.' {
                    return false;
                }
                leading = pathname && s[si] == b'/';
                pi += 1;
                si += 1;
            }
            b'[' => {
                if si >= s.len() {
                    return false;
                }
                if period && leading && s[si] == b'.' {
                    return false;
                }
                if let Some((ok, consumed)) = match_bracket(&pat[pi + 1..], s[si], noescape, pathname, casefold) {
                    if !ok {
                        return false;
                    }
                    leading = pathname && s[si] == b'/';
                    pi += 1 + consumed;
                    si += 1;
                } else {
                    if fold(b'[', casefold) != fold(s[si], casefold) {
                        return false;
                    }
                    leading = false;
                    pi += 1;
                    si += 1;
                }
            }
            b'\\' if !noescape => {
                pi += 1;
                let lit = if pi < pat.len() {
                    let b = pat[pi];
                    pi += 1;
                    b
                } else {
                    b'\\'
                };
                if si >= s.len() || fold(lit, casefold) != fold(s[si], casefold) {
                    return false;
                }
                leading = pathname && s[si] == b'/';
                si += 1;
            }
            lit => {
                if si >= s.len() || fold(lit, casefold) != fold(s[si], casefold) {
                    return false;
                }
                leading = pathname && s[si] == b'/';
                pi += 1;
                si += 1;
            }
        }
    }

    si == s.len()
}

pub fn fnmatch_bytes(pattern: &[u8], string: &[u8], flags: c_int) -> c_int {
    if match_rec(pattern, string, flags, true, 0) { 0 } else { FNM_NOMATCH }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn fnmatch(pattern: *const c_char, string: *const c_char, flags: c_int) -> c_int {
    if pattern.is_null() || string.is_null() {
        return FNM_NOMATCH;
    }
    let mut plen = 0usize;
    while *pattern.add(plen) != 0 {
        plen += 1;
    }
    let mut slen = 0usize;
    while *string.add(slen) != 0 {
        slen += 1;
    }
    let p = core::slice::from_raw_parts(pattern as *const u8, plen);
    let s = core::slice::from_raw_parts(string as *const u8, slen);
    fnmatch_bytes(p, s, flags)
}
