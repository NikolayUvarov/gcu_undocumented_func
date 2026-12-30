//! POSIX `<getopt.h>` (`getopt`, `getopt_long`, `getopt_long_only`, `optarg`, `optind`, `opterr`, `optopt`)
//! (650-DEV-0005).

use core::cell::UnsafeCell;
use core::ffi::{c_char, c_int};
use core::ptr;
use crate::stdio_c::{dprintf};
use crate::string_c::c_strlen;

pub const NO_ARGUMENT: c_int = 0;
pub const REQUIRED_ARGUMENT: c_int = 1;
pub const OPTIONAL_ARGUMENT: c_int = 2;

#[repr(C)]
pub struct LongOption {
    pub name: *const c_char,
    pub has_arg: c_int,
    pub flag: *mut c_int,
    pub val: c_int,
}

#[cfg_attr(target_os = "none", no_mangle)]
pub static mut optarg: *mut c_char = ptr::null_mut();
#[cfg_attr(target_os = "none", no_mangle)]
pub static mut optind: c_int = 1;
#[cfg_attr(target_os = "none", no_mangle)]
pub static mut opterr: c_int = 1;
#[cfg_attr(target_os = "none", no_mangle)]
pub static mut optopt: c_int = 0;

struct SubIndex(UnsafeCell<usize>);
unsafe impl Sync for SubIndex {}
static SUB_POS: SubIndex = SubIndex(UnsafeCell::new(0));

unsafe fn parse_short(argc: c_int, argv: *const *mut c_char, optstring: *const c_char) -> c_int {
    let opt_bytes = core::slice::from_raw_parts(optstring as *const u8, c_strlen(optstring));
    let leading_colon = opt_bytes.first() == Some(&b':');
    let err_ret = if leading_colon { b':' as c_int } else { b'?' as c_int };

    let cur_arg = *argv.add(optind as usize);
    let arg_bytes = core::slice::from_raw_parts(cur_arg as *const u8, c_strlen(cur_arg));
    let pos_ptr = SUB_POS.0.get();
    if *pos_ptr == 0 {
        *pos_ptr = 1;
    }
    let ch = arg_bytes[*pos_ptr];
    *pos_ptr += 1;
    optopt = c_int::from(ch);

    let mut spec_idx = None;
    let start_scan = usize::from(leading_colon || opt_bytes.first() == Some(&b'+') || opt_bytes.first() == Some(&b'-'));
    for i in start_scan..opt_bytes.len() {
        if opt_bytes[i] != b':' && opt_bytes[i] == ch {
            spec_idx = Some(i);
            break;
        }
    }

    let Some(si) = spec_idx else {
        if *pos_ptr >= arg_bytes.len() {
            optind += 1;
            *pos_ptr = 0;
        }
        if opterr != 0 && !leading_colon {
            let _ = dprintf(2, b"getopt: invalid option -- '%c'\n\0".as_ptr() as *const c_char, c_int::from(ch));
        }
        return b'?' as c_int;
    };

    let has_colon = opt_bytes.get(si + 1) == Some(&b':');
    let optional = has_colon && opt_bytes.get(si + 2) == Some(&b':');

    if !has_colon {
        if *pos_ptr >= arg_bytes.len() {
            optind += 1;
            *pos_ptr = 0;
        }
        return c_int::from(ch);
    }

    if *pos_ptr < arg_bytes.len() {
        optarg = cur_arg.add(*pos_ptr);
        optind += 1;
        *pos_ptr = 0;
        return c_int::from(ch);
    }

    *pos_ptr = 0;
    optind += 1;
    if optional {
        optarg = ptr::null_mut();
        return c_int::from(ch);
    }

    if optind < argc {
        optarg = *argv.add(optind as usize);
        optind += 1;
        c_int::from(ch)
    } else {
        if opterr != 0 && !leading_colon {
            let _ = dprintf(
                2,
                b"getopt: option requires an argument -- '%c'\n\0".as_ptr() as *const c_char,
                c_int::from(ch),
            );
        }
        err_ret
    }
}

unsafe fn getopt_internal(
    argc: c_int,
    argv: *const *mut c_char,
    optstring: *const c_char,
    longopts: *const LongOption,
    longindex: *mut c_int,
    long_only: bool,
) -> c_int {
    optarg = ptr::null_mut();
    if argv.is_null() || optstring.is_null() || argc <= 1 {
        return -1;
    }
    let pos_ptr = SUB_POS.0.get();
    if optind <= 0 {
        optind = 1;
        *pos_ptr = 0;
    }
    if optind >= argc {
        return -1;
    }
    let cur_arg = *argv.add(optind as usize);
    if cur_arg.is_null() {
        return -1;
    }
    let len = c_strlen(cur_arg);
    let bytes = core::slice::from_raw_parts(cur_arg as *const u8, len);
    if len < 2 || bytes[0] != b'-' {
        return -1;
    }
    if bytes == b"--" {
        optind += 1;
        *pos_ptr = 0;
        return -1;
    }

    let opt_bytes = core::slice::from_raw_parts(optstring as *const u8, c_strlen(optstring));
    let leading_colon = opt_bytes.first() == Some(&b':');
    let err_ret = if leading_colon { b':' as c_int } else { b'?' as c_int };

    let try_long = !longopts.is_null()
        && *pos_ptr == 0
        && (bytes.starts_with(b"--") || (long_only && len > 2));

    if try_long {
        let prefix_len = if bytes.starts_with(b"--") { 2 } else { 1 };
        let body = &bytes[prefix_len..];
        let (name_slice, eq_pos) = match body.iter().position(|&b| b == b'=') {
            Some(eq) => (&body[..eq], Some(prefix_len + eq)),
            None => (body, None),
        };

        let mut i = 0usize;
        let mut matched: Option<(usize, &LongOption)> = None;
        loop {
            let opt = &*longopts.add(i);
            if opt.name.is_null() {
                break;
            }
            let oname = core::slice::from_raw_parts(opt.name as *const u8, c_strlen(opt.name));
            if oname == name_slice {
                matched = Some((i, opt));
                break;
            }
            i += 1;
        }

        if let Some((idx, opt)) = matched {
            if !longindex.is_null() {
                *longindex = idx as c_int;
            }
            optind += 1;
            match opt.has_arg {
                NO_ARGUMENT => {
                    if eq_pos.is_some() {
                        return b'?' as c_int;
                    }
                }
                REQUIRED_ARGUMENT => {
                    if let Some(eq) = eq_pos {
                        optarg = cur_arg.add(eq + 1);
                    } else if optind < argc {
                        optarg = *argv.add(optind as usize);
                        optind += 1;
                    } else {
                        return err_ret;
                    }
                }
                OPTIONAL_ARGUMENT => {
                    if let Some(eq) = eq_pos {
                        optarg = cur_arg.add(eq + 1);
                    }
                }
                _ => {}
            }
            if !opt.flag.is_null() {
                *opt.flag = opt.val;
                return 0;
            }
            return opt.val;
        } else if bytes.starts_with(b"--") {
            optind += 1;
            optopt = 0;
            return b'?' as c_int;
        }
    }

    parse_short(argc, argv, optstring)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn getopt(argc: c_int, argv: *const *mut c_char, optstring: *const c_char) -> c_int {
    getopt_internal(argc, argv, optstring, ptr::null(), ptr::null_mut(), false)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn getopt_long(
    argc: c_int,
    argv: *const *mut c_char,
    optstring: *const c_char,
    longopts: *const LongOption,
    longindex: *mut c_int,
) -> c_int {
    getopt_internal(argc, argv, optstring, longopts, longindex, false)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn getopt_long_only(
    argc: c_int,
    argv: *const *mut c_char,
    optstring: *const c_char,
    longopts: *const LongOption,
    longindex: *mut c_int,
) -> c_int {
    getopt_internal(argc, argv, optstring, longopts, longindex, true)
}
