//! Clocks (`clock_gettime`, `gettimeofday`, `time`, `gmtime_r`), sleep (`nanosleep`, `usleep`, `sleep`) and entropy
//! (`getrandom`, `arc4random_buf`) over `libmind` (650-DEV-0002 Phase A).

use core::cell::UnsafeCell;
use core::ffi::{c_char, c_int, c_long, c_uint, c_void};
use core::ptr;
use mind::abi::{SLOT_RTC, SYSCALL_CLOCK};
use mind::idl::rtc;
use mind::ipc::Endpoint;
use mind::sys::syscall;
use mind::wallclock::WallClock;
use crate::errno_c::{fail, fail_i32, EINVAL};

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

struct GlobalWall(UnsafeCell<WallState>);
unsafe impl Sync for GlobalWall {}
static WALL: GlobalWall = GlobalWall(UnsafeCell::new(WallState { clock: WallClock::new(), cached_days: 0 }));

pub fn monotonic_ns_and_res() -> (u64, u64) {
    let raw = syscall(SYSCALL_CLOCK, 0, 0, [0; 4]);
    (raw.result as u64, (raw.arg2 as u64).max(1))
}

pub fn realtime_timespec() -> Timespec {
    let (now_ns, _) = monotonic_ns_and_res();
    let state = unsafe { &mut *WALL.0.get() };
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
pub unsafe extern "C" fn arc4random_buf(buf: *mut c_void, nbytes: usize) {
    if !buf.is_null() && nbytes > 0 {
        let out = core::slice::from_raw_parts_mut(buf as *mut u8, nbytes);
        mind::random::fill(out);
    }
}
