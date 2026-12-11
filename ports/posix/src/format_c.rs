//! Pure-Rust `printf` / `snprintf` engine (650-DEV-0002 Phase A).
//! Separated from `VaList` extraction so all formatting rules (`%d`, `%u`, `%ld`, `%lld`, `%zu`, `%x`, `%X`, `%o`,
//! `%p`, `%s`, `%.*s`, `%c`, `%f`, `%.Nf`, width/zero-padding/left-align/sign) are host-tested in `tests/posix_host.rs`.
#![forbid(unsafe_code)]

use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug)]
pub enum PrintfArg<'a> {
    Signed(i64),
    Unsigned(u64),
    Float(f64),
    Str(Option<&'a [u8]>), // NUL-terminated or bounded slice
    Char(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpecNeed {
    SignedInt,   // int
    SignedLong,  // long / ssize_t / ptrdiff_t
    SignedLongLong,
    UnsignedInt,
    UnsignedLong, // unsigned long / size_t / uintptr_t
    UnsignedLongLong,
    Float,
    Str,
    Ptr,
    Char,
}

#[derive(Clone, Copy, Debug)]
pub struct ParsedSpec {
    pub left_align: bool,
    pub plus_sign: bool,
    pub space_sign: bool,
    pub alt_form: bool,
    pub zero_pad: bool,
    pub width_star: bool,
    pub width: usize,
    pub prec_star: bool,
    pub precision: Option<usize>,
    pub conv: u8,
    pub need: SpecNeed,
    pub end_idx: usize,
}

/// Parses one `%...` conversion specifier starting right after `%` (`fmt[start..]`).
pub fn parse_spec(fmt: &[u8], mut i: usize) -> Option<ParsedSpec> {
    let mut left_align = false;
    let mut plus_sign = false;
    let mut space_sign = false;
    let mut alt_form = false;
    let mut zero_pad = false;

    while i < fmt.len() {
        match fmt[i] {
            b'-' => left_align = true,
            b'+' => plus_sign = true,
            b' ' => space_sign = true,
            b'#' => alt_form = true,
            b'0' => zero_pad = true,
            _ => break,
        }
        i += 1;
    }

    let mut width_star = false;
    let mut width = 0usize;
    if i < fmt.len() && fmt[i] == b'*' {
        width_star = true;
        i += 1;
    } else {
        while i < fmt.len() && fmt[i].is_ascii_digit() {
            width = width.saturating_mul(10).saturating_add(usize::from(fmt[i] - b'0'));
            i += 1;
        }
    }

    let mut prec_star = false;
    let mut precision = None;
    if i < fmt.len() && fmt[i] == b'.' {
        i += 1;
        if i < fmt.len() && fmt[i] == b'*' {
            prec_star = true;
            i += 1;
        } else {
            let mut p = 0usize;
            while i < fmt.len() && fmt[i].is_ascii_digit() {
                p = p.saturating_mul(10).saturating_add(usize::from(fmt[i] - b'0'));
                i += 1;
            }
            precision = Some(p);
        }
    }

    #[derive(Clone, Copy)]
    enum LenMod {
        None,
        Hh,
        H,
        L,
        Ll,
        Z,
        T,
        J,
    }
    let mut len_mod = LenMod::None;
    if i < fmt.len() {
        match fmt[i] {
            b'h' => {
                i += 1;
                if i < fmt.len() && fmt[i] == b'h' {
                    len_mod = LenMod::Hh;
                    i += 1;
                } else {
                    len_mod = LenMod::H;
                }
            }
            b'l' => {
                i += 1;
                if i < fmt.len() && fmt[i] == b'l' {
                    len_mod = LenMod::Ll;
                    i += 1;
                } else {
                    len_mod = LenMod::L;
                }
            }
            b'z' => {
                len_mod = LenMod::Z;
                i += 1;
            }
            b't' => {
                len_mod = LenMod::T;
                i += 1;
            }
            b'j' => {
                len_mod = LenMod::J;
                i += 1;
            }
            _ => {}
        }
    }

    let &conv = fmt.get(i)?;
    let end_idx = i + 1;
    let need = match conv {
        b'd' | b'i' => match len_mod {
            LenMod::None | LenMod::Hh | LenMod::H => SpecNeed::SignedInt,
            LenMod::L | LenMod::Z | LenMod::T => SpecNeed::SignedLong,
            LenMod::Ll | LenMod::J => SpecNeed::SignedLongLong,
        },
        b'u' | b'x' | b'X' | b'o' => match len_mod {
            LenMod::None | LenMod::Hh | LenMod::H => SpecNeed::UnsignedInt,
            LenMod::L | LenMod::Z | LenMod::T => SpecNeed::UnsignedLong,
            LenMod::Ll | LenMod::J => SpecNeed::UnsignedLongLong,
        },
        b'f' | b'F' | b'g' | b'G' | b'e' | b'E' => SpecNeed::Float,
        b's' => SpecNeed::Str,
        b'p' => SpecNeed::Ptr,
        b'c' => SpecNeed::Char,
        _ => return None,
    };

    Some(ParsedSpec {
        left_align,
        plus_sign,
        space_sign,
        alt_form,
        zero_pad,
        width_star,
        width,
        prec_star,
        precision,
        conv,
        need,
        end_idx,
    })
}

pub fn render_one(spec: &ParsedSpec, arg: PrintfArg<'_>, out: &mut Vec<u8>) {
    let mut prefix: &[u8] = b"";
    let mut body = Vec::new();

    match (spec.conv, arg) {
        (b'c', PrintfArg::Char(ch)) => {
            body.push(ch);
        }
        (b's', PrintfArg::Str(opt)) => {
            let raw = opt.unwrap_or(b"(null)");
            let nul_pos = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            let slice = &raw[..nul_pos];
            let take = spec.precision.map_or(slice.len(), |p| p.min(slice.len()));
            body.extend_from_slice(&slice[..take]);
        }
        (b'p', PrintfArg::Unsigned(addr)) => {
            if addr == 0 {
                body.extend_from_slice(b"(nil)");
            } else {
                prefix = b"0x";
                format_radix(addr, 16, false, spec.precision.unwrap_or(1), &mut body);
            }
        }
        (b'd' | b'i', PrintfArg::Signed(v)) => {
            let mag = if v < 0 {
                prefix = b"-";
                v.wrapping_neg() as u64
            } else {
                if spec.plus_sign {
                    prefix = b"+";
                } else if spec.space_sign {
                    prefix = b" ";
                }
                v as u64
            };
            format_radix(mag, 10, false, spec.precision.unwrap_or(1), &mut body);
        }
        (b'u' | b'x' | b'X' | b'o', PrintfArg::Unsigned(v)) => {
            let (radix, upper) = match spec.conv {
                b'o' => (8, false),
                b'x' => (16, false),
                b'X' => (16, true),
                _ => (10, false),
            };
            if spec.alt_form && v != 0 {
                prefix = match spec.conv {
                    b'x' => b"0x",
                    b'X' => b"0X",
                    b'o' => b"0",
                    _ => b"",
                };
            }
            format_radix(v, radix, upper, spec.precision.unwrap_or(1), &mut body);
        }
        (b'f' | b'F' | b'g' | b'G' | b'e' | b'E', PrintfArg::Float(mut f)) => {
            if f.is_nan() {
                body.extend_from_slice(b"nan");
            } else if f.is_infinite() {
                if f.is_sign_negative() {
                    prefix = b"-";
                }
                body.extend_from_slice(b"inf");
            } else {
                if f.is_sign_negative() {
                    prefix = b"-";
                    f = -f;
                } else if spec.plus_sign {
                    prefix = b"+";
                } else if spec.space_sign {
                    prefix = b" ";
                }
                let prec = spec.precision.unwrap_or(6).min(12);
                format_fixed_float(f, prec, &mut body);
            }
        }
        _ => {}
    }

    let total = prefix.len() + body.len();
    let pad = spec.width.saturating_sub(total);
    let use_zero = spec.zero_pad && !spec.left_align && (spec.precision.is_none() || matches!(spec.conv, b'f' | b'F'));

    if !spec.left_align && !use_zero {
        out.extend(core::iter::repeat_n(b' ', pad));
    }
    out.extend_from_slice(prefix);
    if !spec.left_align && use_zero {
        out.extend(core::iter::repeat_n(b'0', pad));
    }
    out.extend_from_slice(&body);
    if spec.left_align {
        out.extend(core::iter::repeat_n(b' ', pad));
    }
}

fn format_radix(mut val: u64, radix: u64, upper: bool, min_digits: usize, out: &mut Vec<u8>) {
    if val == 0 && min_digits == 0 {
        return;
    }
    let digits = if upper { b"0123456789ABCDEF" } else { b"0123456789abcdef" };
    let mut tmp = [0u8; 64];
    let mut at = 64usize;
    if val == 0 {
        at -= 1;
        tmp[at] = b'0';
    } else {
        while val > 0 {
            at -= 1;
            tmp[at] = digits[(val % radix) as usize];
            val /= radix;
        }
    }
    let produced = 64 - at;
    if min_digits > produced {
        out.extend(core::iter::repeat_n(b'0', min_digits - produced));
    }
    out.extend_from_slice(&tmp[at..64]);
}

fn format_fixed_float(val: f64, prec: usize, out: &mut Vec<u8>) {
    let mut scale = 1u64;
    for _ in 0..prec {
        scale = scale.saturating_mul(10);
    }
    let scaled = val * (scale as f64) + 0.5;
    if scaled >= (u64::MAX as f64) {
        let s = String::from("ovf");
        out.extend_from_slice(s.as_bytes());
        return;
    }
    let total = scaled as u64;
    let whole = total / scale;
    let frac = total % scale;
    format_radix(whole, 10, false, 1, out);
    if prec > 0 {
        out.push(b'.');
        format_radix(frac, 10, false, prec, out);
    }
}

/// Formats `fmt` using an explicit slice of `PrintfArg`s (used by host unit tests).
pub fn format_args_slice(fmt: &[u8], args: &[PrintfArg<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut arg_idx = 0usize;
    while i < fmt.len() {
        if fmt[i] != b'%' {
            out.push(fmt[i]);
            i += 1;
            continue;
        }
        i += 1;
        if i < fmt.len() && fmt[i] == b'%' {
            out.push(b'%');
            i += 1;
            continue;
        }
        let Some(mut spec) = parse_spec(fmt, i) else {
            out.push(b'%');
            continue;
        };
        if spec.width_star {
            if let Some(PrintfArg::Signed(w)) = args.get(arg_idx) {
                arg_idx += 1;
                if *w < 0 {
                    spec.left_align = true;
                    spec.width = w.unsigned_abs() as usize;
                } else {
                    spec.width = *w as usize;
                }
            }
        }
        if spec.prec_star {
            if let Some(PrintfArg::Signed(p)) = args.get(arg_idx) {
                arg_idx += 1;
                spec.precision = (*p >= 0).then_some(*p as usize);
            }
        }
        if let Some(&arg) = args.get(arg_idx) {
            arg_idx += 1;
            render_one(&spec, arg, &mut out);
        }
        i = spec.end_idx;
    }
    out
}
