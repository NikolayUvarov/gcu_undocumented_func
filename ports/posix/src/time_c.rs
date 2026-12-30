//! Clocks (`clock_gettime`, `gettimeofday`, `time`, `gmtime_r`), sleep (`nanosleep`, `usleep`, `sleep`) and entropy
//! (`getrandom`, `arc4random_buf`) over `libmind` (650-DEV-0002 Phase A).

use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::ffi::{c_char, c_int, c_long, c_uint, c_void};
use core::ptr;
use mind::abi::{CAP_KIND_ENDPOINT, SLOT_RTC, SYSCALL_CLOCK};
use mind::idl::rtc;
use mind::ipc::Endpoint;
use mind::sys::syscall;
use mind::wallclock::WallClock;
use crate::errno_c::{fail, fail_i32, EINVAL, EIO};
use crate::sync_lock::PosixMutex;

pub const CLOCK_REALTIME: c_int = 0;
pub const CLOCK_MONOTONIC: c_int = 1;
pub const CLOCK_MONOTONIC_RAW: c_int = 4;
pub const CLOCK_MONOTONIC_COARSE: c_int = 6;

/// Seconds between 1970-01-01 00:00:00 UTC and 2000-01-01 00:00:00 UTC (`rtc.wit` epoch).
const UNIX_2000_OFFSET_SECS: i64 = 946_684_800;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Timespec {
    pub tv_sec: i64,
    pub tv_nsec: c_long,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Timeval {
    pub tv_sec: i64,
    pub tv_usec: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Tm {
    pub tm_sec: c_int,
    pub tm_min: c_int,
    pub tm_hour: c_int,
    pub tm_mday: c_int,
    pub tm_mon: c_int,
    pub tm_year: c_int,
    pub tm_wday: c_int,
    pub tm_yday: c_int,
    pub tm_isdst: c_int,
    pub tm_gmtoff: c_long,
    pub tm_zone: *const c_char,
}

struct WallState {
    clock: WallClock,
    cached_days: u32,
}

static WALL: PosixMutex<WallState> =
    PosixMutex::new(WallState { clock: WallClock::new(), cached_days: 0 });

pub fn monotonic_ns_and_res() -> (u64, u64) {
    let raw = syscall(SYSCALL_CLOCK, 0, 0, [0; 4]);
    (raw.result as u64, (raw.arg2 as u64).max(1))
}

pub fn realtime_timespec() -> Timespec {
    let (now_ns, _) = monotonic_ns_and_res();
    if mind::dev::cap_info(SLOT_RTC).0 != CAP_KIND_ENDPOINT {
        return Timespec {
            tv_sec: UNIX_2000_OFFSET_SECS + (now_ns / 1_000_000_000) as i64,
            tv_nsec: (now_ns % 1_000_000_000) as c_long,
        };
    }
    let mut state = WALL.lock();
    let rtc_ep = Endpoint(SLOT_RTC);
    let secs_in_day = state.clock.seconds(now_ns, || rtc::now(rtc_ep).ok().flatten().map(|s| s as usize));
    if state.clock.date_due() {
        if let Ok(Some(days)) = rtc::date(rtc_ep) {
            state.cached_days = days;
        }
    }
    if let Some(sec_day) = secs_in_day {
        let unix_sec = UNIX_2000_OFFSET_SECS + i64::from(state.cached_days) * 86_400 + (sec_day as i64);
        let sub_ns = (now_ns % 1_000_000_000) as c_long;
        Timespec { tv_sec: unix_sec, tv_nsec: sub_ns }
    } else {
        Timespec {
            tv_sec: UNIX_2000_OFFSET_SECS + (now_ns / 1_000_000_000) as i64,
            tv_nsec: (now_ns % 1_000_000_000) as c_long,
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn clock_gettime(clk_id: c_int, tp: *mut Timespec) -> c_int {
    if tp.is_null() {
        return fail_i32(EINVAL);
    }
    match clk_id {
        CLOCK_MONOTONIC | CLOCK_MONOTONIC_RAW | CLOCK_MONOTONIC_COARSE => {
            let (ns, _) = monotonic_ns_and_res();
            *tp = Timespec {
                tv_sec: (ns / 1_000_000_000) as i64,
                tv_nsec: (ns % 1_000_000_000) as c_long,
            };
            0
        }
        CLOCK_REALTIME => {
            *tp = realtime_timespec();
            0
        }
        _ => fail_i32(EINVAL),
    }
}

#[no_mangle]
pub unsafe extern "C" fn clock_getres(clk_id: c_int, res: *mut Timespec) -> c_int {
    match clk_id {
        CLOCK_MONOTONIC | CLOCK_MONOTONIC_RAW | CLOCK_MONOTONIC_COARSE | CLOCK_REALTIME => {
            if !res.is_null() {
                let (_, r_ns) = monotonic_ns_and_res();
                *res = Timespec {
                    tv_sec: (r_ns / 1_000_000_000) as i64,
                    tv_nsec: (r_ns % 1_000_000_000) as c_long,
                };
            }
            0
        }
        _ => fail_i32(EINVAL),
    }
}

#[no_mangle]
pub unsafe extern "C" fn gettimeofday(tv: *mut Timeval, _tz: *mut c_void) -> c_int {
    if !tv.is_null() {
        let ts = realtime_timespec();
        *tv = Timeval { tv_sec: ts.tv_sec, tv_usec: (ts.tv_nsec as i64) / 1000 };
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn time(tloc: *mut i64) -> i64 {
    let sec = realtime_timespec().tv_sec;
    if !tloc.is_null() {
        *tloc = sec;
    }
    sec
}

#[no_mangle]
pub unsafe extern "C" fn gmtime_r(timep: *const i64, result: *mut Tm) -> *mut Tm {
    if timep.is_null() || result.is_null() {
        return ptr::null_mut();
    }
    let t = *timep;
    let days = t.div_euclid(86_400);
    let rem = t.rem_euclid(86_400);
    // Howard Hinnant's civil-from-days algorithm.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    let is_leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
    let month_offsets = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let yday = month_offsets[(m - 1) as usize] + (d as c_int - 1) + c_int::from(is_leap && m > 2);

    *result = Tm {
        tm_sec: (rem % 60) as c_int,
        tm_min: ((rem / 60) % 60) as c_int,
        tm_hour: (rem / 3600) as c_int,
        tm_mday: d as c_int,
        tm_mon: (m - 1) as c_int,
        tm_year: (year - 1900) as c_int,
        tm_wday: (days + 4).rem_euclid(7) as c_int,
        tm_yday: yday,
        tm_isdst: 0,
        tm_gmtoff: 0,
        tm_zone: b"UTC\0".as_ptr() as *const c_char,
    };
    result
}

struct GmCell(UnsafeCell<Tm>);
unsafe impl Sync for GmCell {}
static GM_BUF: GmCell = GmCell(UnsafeCell::new(Tm {
    tm_sec: 0,
    tm_min: 0,
    tm_hour: 0,
    tm_mday: 1,
    tm_mon: 0,
    tm_year: 70,
    tm_wday: 4,
    tm_yday: 0,
    tm_isdst: 0,
    tm_gmtoff: 0,
    tm_zone: ptr::null(),
}));

#[no_mangle]
pub unsafe extern "C" fn gmtime(timep: *const i64) -> *mut Tm {
    gmtime_r(timep, GM_BUF.0.get())
}

#[no_mangle]
pub unsafe extern "C" fn localtime_r(timep: *const i64, result: *mut Tm) -> *mut Tm {
    gmtime_r(timep, result)
}

#[no_mangle]
pub unsafe extern "C" fn localtime(timep: *const i64) -> *mut Tm {
    gmtime(timep)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn difftime(time1: i64, time0: i64) -> f64 {
    (time1 as f64) - (time0 as f64)
}

/// Howard Hinnant's `days_from_civil` (days since 1970-01-01 UTC).
pub fn days_from_civil(year: i64, month_1_based: i64, day: i64) -> i64 {
    let y = year - i64::from(month_1_based <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = month_1_based + if month_1_based > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn mktime(tm: *mut Tm) -> i64 {
    if tm.is_null() {
        return -1;
    }
    let raw_year = i64::from((*tm).tm_year) + 1900;
    let raw_mon = i64::from((*tm).tm_mon);
    let year = raw_year + raw_mon.div_euclid(12);
    let mon0 = raw_mon.rem_euclid(12);
    let days = days_from_civil(year, mon0 + 1, 1) + (i64::from((*tm).tm_mday) - 1);
    let secs = days * 86_400
        + i64::from((*tm).tm_hour) * 3_600
        + i64::from((*tm).tm_min) * 60
        + i64::from((*tm).tm_sec);
    let _ = gmtime_r(&secs, tm);
    secs
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn timegm(tm: *mut Tm) -> i64 {
    mktime(tm)
}

#[repr(C)]
pub struct TzName([*mut c_char; 2]);
unsafe impl Sync for TzName {}

static mut UTC_NAME_BUF: [u8; 4] = *b"UTC\0";

#[no_mangle]
pub static mut tzname: [*mut c_char; 2] = [
    &raw mut UTC_NAME_BUF as *mut c_char,
    &raw mut UTC_NAME_BUF as *mut c_char,
];

fn push_dec2(out: &mut Vec<u8>, v: i32, pad: u8) {
    let n = v.clamp(0, 99) as u8;
    if n < 10 {
        out.push(pad);
    } else {
        out.push(b'0' + (n / 10));
    }
    out.push(b'0' + (n % 10));
}

fn push_dec_i64(out: &mut Vec<u8>, mut v: i64, min_width: usize) {
    if v < 0 {
        out.push(b'-');
        v = -v;
    }
    let mut digits = [0u8; 24];
    let mut k = 0usize;
    if v == 0 {
        digits[0] = b'0';
        k = 1;
    } else {
        while v > 0 {
            digits[k] = b'0' + ((v % 10) as u8);
            v /= 10;
            k += 1;
        }
    }
    while k < min_width {
        digits[k] = b'0';
        k += 1;
    }
    while k > 0 {
        k -= 1;
        out.push(digits[k]);
    }
}

pub fn format_strftime_bytes(fmt: &[u8], tm: &Tm) -> Vec<u8> {
    const WDAYS_SHORT: [&[u8]; 7] = [b"Sun", b"Mon", b"Tue", b"Wed", b"Thu", b"Fri", b"Sat"];
    const WDAYS_FULL: [&[u8]; 7] = [
        b"Sunday", b"Monday", b"Tuesday", b"Wednesday", b"Thursday", b"Friday", b"Saturday",
    ];
    const MONS_SHORT: [&[u8]; 12] = [
        b"Jan", b"Feb", b"Mar", b"Apr", b"May", b"Jun", b"Jul", b"Aug", b"Sep", b"Oct", b"Nov", b"Dec",
    ];
    const MONS_FULL: [&[u8]; 12] = [
        b"January", b"February", b"March", b"April", b"May", b"June",
        b"July", b"August", b"September", b"October", b"November", b"December",
    ];

    let mut out = Vec::new();
    let year = i64::from(tm.tm_year) + 1900;
    let mon_idx = (tm.tm_mon.clamp(0, 11)) as usize;
    let wday_idx = (tm.tm_wday.rem_euclid(7)) as usize;

    let mut i = 0usize;
    while i < fmt.len() {
        if fmt[i] != b'%' {
            out.push(fmt[i]);
            i += 1;
            continue;
        }
        i += 1;
        if i >= fmt.len() {
            break;
        }
        match fmt[i] {
            b'%' => out.push(b'%'),
            b'n' => out.push(b'\n'),
            b't' => out.push(b'\t'),
            b'Y' => push_dec_i64(&mut out, year, 4),
            b'y' => push_dec2(&mut out, year.rem_euclid(100) as i32, b'0'),
            b'm' => push_dec2(&mut out, tm.tm_mon + 1, b'0'),
            b'd' => push_dec2(&mut out, tm.tm_mday, b'0'),
            b'e' => push_dec2(&mut out, tm.tm_mday, b' '),
            b'H' => push_dec2(&mut out, tm.tm_hour, b'0'),
            b'I' => {
                let h12 = match tm.tm_hour % 12 { 0 => 12, h => h };
                push_dec2(&mut out, h12, b'0');
            }
            b'M' => push_dec2(&mut out, tm.tm_min, b'0'),
            b'S' => push_dec2(&mut out, tm.tm_sec, b'0'),
            b'F' => {
                push_dec_i64(&mut out, year, 4);
                out.push(b'-');
                push_dec2(&mut out, tm.tm_mon + 1, b'0');
                out.push(b'-');
                push_dec2(&mut out, tm.tm_mday, b'0');
            }
            b'T' => {
                push_dec2(&mut out, tm.tm_hour, b'0');
                out.push(b':');
                push_dec2(&mut out, tm.tm_min, b'0');
                out.push(b':');
                push_dec2(&mut out, tm.tm_sec, b'0');
            }
            b'R' => {
                push_dec2(&mut out, tm.tm_hour, b'0');
                out.push(b':');
                push_dec2(&mut out, tm.tm_min, b'0');
            }
            b'D' => {
                push_dec2(&mut out, tm.tm_mon + 1, b'0');
                out.push(b'/');
                push_dec2(&mut out, tm.tm_mday, b'0');
                out.push(b'/');
                push_dec2(&mut out, year.rem_euclid(100) as i32, b'0');
            }
            b'a' => out.extend_from_slice(WDAYS_SHORT[wday_idx]),
            b'A' => out.extend_from_slice(WDAYS_FULL[wday_idx]),
            b'b' | b'h' => out.extend_from_slice(MONS_SHORT[mon_idx]),
            b'B' => out.extend_from_slice(MONS_FULL[mon_idx]),
            b'w' => out.push(b'0' + (wday_idx as u8)),
            b'j' => push_dec_i64(&mut out, i64::from(tm.tm_yday + 1), 3),
            b'p' => out.extend_from_slice(if tm.tm_hour < 12 { b"AM" } else { b"PM" }),
            b'Z' => out.extend_from_slice(b"UTC"),
            b'z' => out.extend_from_slice(b"+0000"),
            b's' => {
                let mut copy = *tm;
                let epoch = unsafe { mktime(&mut copy) };
                push_dec_i64(&mut out, epoch, 1);
            }
            other => {
                out.push(b'%');
                out.push(other);
            }
        }
        i += 1;
    }
    out
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn strftime(s: *mut c_char, max: usize, format: *const c_char, tm: *const Tm) -> usize {
    if s.is_null() || max == 0 || format.is_null() || tm.is_null() {
        return 0;
    }
    let mut flen = 0usize;
    while *format.add(flen) != 0 {
        flen += 1;
    }
    let rendered = format_strftime_bytes(core::slice::from_raw_parts(format as *const u8, flen), &*tm);
    if rendered.len() + 1 > max {
        *s = 0;
        return 0;
    }
    ptr::copy_nonoverlapping(rendered.as_ptr() as *const c_char, s, rendered.len());
    *s.add(rendered.len()) = 0;
    rendered.len()
}

#[no_mangle]
pub unsafe extern "C" fn nanosleep(req: *const Timespec, rem: *mut Timespec) -> c_int {
    if req.is_null() || (*req).tv_sec < 0 || (*req).tv_nsec < 0 || (*req).tv_nsec >= 1_000_000_000 {
        return fail_i32(EINVAL);
    }
    let ms = ((*req).tv_sec as usize)
        .saturating_mul(1000)
        .saturating_add((((*req).tv_nsec as usize) + 999_999) / 1_000_000);
    if ms > 0 {
        mind::time::sleep(ms);
    }
    if !rem.is_null() {
        *rem = Timespec { tv_sec: 0, tv_nsec: 0 };
    }
    0
}

#[no_mangle]
pub extern "C" fn usleep(usec: u32) -> c_int {
    let ms = ((usec as usize) + 999) / 1000;
    if ms > 0 {
        mind::time::sleep(ms);
    }
    0
}

#[no_mangle]
pub extern "C" fn sleep(seconds: c_uint) -> c_uint {
    if seconds > 0 {
        mind::time::sleep((seconds as usize).saturating_mul(1000));
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn getrandom(buf: *mut c_void, buflen: usize, _flags: c_uint) -> isize {
    if buf.is_null() && buflen > 0 {
        return fail(EINVAL);
    }
    if buflen > 0 {
        let out = core::slice::from_raw_parts_mut(buf as *mut u8, buflen);
        mind::random::fill(out);
    }
    buflen as isize
}

#[no_mangle]
pub unsafe extern "C" fn getentropy(buf: *mut c_void, buflen: usize) -> c_int {
    if buflen > 256 {
        return fail_i32(EIO);
    }
    if buf.is_null() && buflen > 0 {
        return fail_i32(EINVAL);
    }
    if buflen > 0 {
        let out = core::slice::from_raw_parts_mut(buf as *mut u8, buflen);
        mind::random::fill(out);
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn arc4random_buf(buf: *mut c_void, nbytes: usize) {
    if !buf.is_null() && nbytes > 0 {
        let out = core::slice::from_raw_parts_mut(buf as *mut u8, nbytes);
        mind::random::fill(out);
    }
}
