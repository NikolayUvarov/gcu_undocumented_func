// skeleton's parts that need no system (205-APP-0195): its argument and the lines it says.
use alloc::format;
use alloc::string::String;

pub const USAGE: &str = "skeleton — the smallest native program a port starts from: its clocks, its log, the grants it asked for, and how it is stopped.\n\
Usage: skeleton [--pass] [SECONDS]  (1 to 3600, default 5)\n\
It says the monotonic and the wall clock, whether each grant it asked for was lent (the system information, the network,\n\
the camera) and whether the service answers, then a line a second. In the console Esc or Ctrl+C stops it; started with\n\
`run skeleton &`, `kill PID` does. --pass: it also starts a second skeleton in the background with copies of what it was\n\
lent, as a recorder starts a worker, and names its PID: `logs PID` shows what the second one got.";

pub const DEFAULT_SECONDS: u32 = 5;
pub const MAX_SECONDS: u32 = 3600;

/// The seconds to run, from the whole argument text.
pub fn seconds(args: &str) -> Result<u32, &'static str> {
    let args = args.trim();
    if args.is_empty() { return Ok(DEFAULT_SECONDS); }
    match args.parse::<u32>() {
        Ok(n) if (1..=MAX_SECONDS).contains(&n) => Ok(n),
        _ => Err("skeleton: SECONDS is a number from 1 to 3600"),
    }
}

/// How it runs: alone, passing its grants on to a second program it starts, or as that second program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode { Alone, Pass, Passed }

/// The arguments of the second program `--pass` starts.
pub const PASSED: &str = "--passed";

/// The mode and the seconds, from the whole argument text: `[--pass] [SECONDS]`, or `--passed [SECONDS]`.
pub fn mode(args: &str) -> Result<(Mode, u32), &'static str> {
    let args = args.trim();
    let (mode, rest) = match args.split_once(' ').map_or((args, ""), |(first, rest)| (first, rest)) {
        ("--pass", rest) => (Mode::Pass, rest),
        (PASSED, rest) => (Mode::Passed, rest),
        _ => (Mode::Alone, args),
    };
    seconds(rest)
        .map(|seconds| (mode, seconds))
        .map_err(|error| if mode == Mode::Alone && args.starts_with('-') { "skeleton: the arguments are [--pass] [SECONDS]" } else { error })
}

/// The line of the program that passed its grants: what it passed, to which PID.
pub fn passed(names: &[&str], pid: u64) -> String {
    if names.is_empty() { return format!("SKELETON: PASSED NOTHING (NONE LENT) TO A SECOND PROGRAM, PID {}", pid); }
    format!("SKELETON: PASSED {} TO A SECOND PROGRAM, PID {}", names.join(", "), pid)
}

/// The second program's first line.
pub const STARTED_BY: &str = "SKELETON: STARTED BY ANOTHER PROGRAM, WITH THE GRANTS IT PASSED";

/// The camera service's answer: the cameras it lists.
pub fn camera(count: usize) -> String {
    format!("SKELETON: CAMERA ANSWERED: {} CAMERA{}", count, if count == 1 { "" } else { "S" })
}

/// The monotonic clock's line: `now_ns` since boot, its resolution, and what it counts (`tsc_hz` 0: the tick).
pub fn monotonic(now_ns: u64, resolution_ns: u64, tsc_hz: u64) -> String {
    let source = if tsc_hz == 0 { String::from("THE TICK") } else { format!("THE TSC AT {} HZ", tsc_hz) };
    format!("SKELETON: MONOTONIC CLOCK {} MS SINCE BOOT, RESOLUTION {} NS, FROM {}", now_ns / 1_000_000, resolution_ns, source)
}

/// The wall clock's line: the local date and time of day and the zone in minutes east of UTC, or none.
pub fn wall(local: Option<((u32, u32, u32), u32)>, zone_minutes: i32) -> String {
    let Some(((year, month, day), seconds)) = local else { return String::from("SKELETON: NO WALL CLOCK (THE RTC SERVICE DID NOT ANSWER)") };
    let sign = if zone_minutes < 0 { '-' } else { '+' };
    let zone = zone_minutes.unsigned_abs();
    format!("SKELETON: WALL CLOCK {:04}-{:02}-{:02} {:02}:{:02}:{:02}, ZONE UTC{}{:02}:{:02}", year, month, day,
            seconds / 3600, seconds / 60 % 60, seconds % 60, sign, zone / 60, zone % 60)
}

/// A grant's line: lent, or not; the program cannot tell a refusal from a missing service, the shell says which.
pub fn grant(name: &str, lent: bool) -> String {
    if lent { format!("SKELETON: {} LENT", name) } else { format!("SKELETON: {} NOT LENT (REFUSED, OR NO SUCH SERVICE)", name) }
}

/// The system information client's answer: the uptime and the one-minute load in hundredths.
pub fn sysinfo(uptime_ms: u64, load: u32) -> String {
    format!("SKELETON: SYSINFO ANSWERED: UP {} S, LOAD {}.{:02}", uptime_ms / 1000, load / 100, load % 100)
}

/// When tick `tick` (from 1) of a run that began at `start_ns` is due.
pub fn due(start_ns: u64, tick: u32) -> u64 { start_ns + tick as u64 * 1_000_000_000 }

/// How long to sleep for a tick due at `due_ns`, at `now_ns`: None once it is due.
pub fn wait_ms(now_ns: u64, due_ns: u64) -> Option<usize> {
    (now_ns < due_ns).then(|| ((due_ns - now_ns).div_ceil(1_000_000)).max(1) as usize)
}
