#![no_std]
#![no_main]
// skeleton (205-APP-0195): the smallest native program a port starts from. Its entry, the monotonic and the wall
// clock, lines into its log, the grants it asked for and whether each was lent, and a run the user or the shell stops.
extern crate alloc;

mod report;

use alloc::format;
use alloc::vec::Vec;
use mind::abi::{BootInfo, SLOT_CAMERA, SLOT_NETWORK, SLOT_SYSINFO};
use mind::idl::{loader, sysinfo, video};
use mind::ipc::Endpoint;
use mind::time::monotonic_ns;
use report::Mode;

// Console: its lines go to the shell that started it. The rest the launcher lends if it may.
mind::request!(REQUEST_CONSOLE | REQUEST_SYSINFO | REQUEST_NETWORK | REQUEST_CAMERA);

mind::entry!(main);

fn main(_info: &'static BootInfo) {
    mind::about!(report::USAGE);
    let (mode, seconds) = match report::mode(mind::process::args_str()) {
        Ok(chosen) => chosen,
        Err(error) => { mind::println!("{}", error); return; }
    };
    if mode == Mode::Passed { mind::println!("{}", report::STARTED_BY); }
    let start = monotonic_ns();
    let (_, resolution, tsc_hz) = mind::time::clock_info();
    mind::println!("{}", report::monotonic(start, resolution, tsc_hz));
    mind::println!("{}", report::wall(mind::rtc::local_date_time(), mind::rtc::zone().minutes()));
    // A slot the launcher filled holds a capability; an empty one reads as kind 0.
    let lent = |slot| mind::dev::cap_info(slot).0 != 0;
    mind::println!("{}", report::grant("SYSINFO", lent(SLOT_SYSINFO)));
    if lent(SLOT_SYSINFO) {
        match sysinfo::load(Endpoint::SYSINFO) {
            Ok(Ok(load)) => mind::println!("{}", report::sysinfo(load.uptime_ms, load.one)),
            Ok(Err(error)) => mind::println!("SKELETON: SYSINFO REFUSED THE CALL: {:?}", error),
            Err(error) => mind::println!("SKELETON: SYSINFO DID NOT ANSWER: {:?}", error),
        }
    }
    mind::println!("{}", report::grant("NETWORK", lent(SLOT_NETWORK)));
    mind::println!("{}", report::grant("CAMERA", lent(SLOT_CAMERA)));
    if lent(SLOT_CAMERA) {
        match video::cameras(Endpoint(SLOT_CAMERA)) {
            Ok(cameras) => mind::println!("{}", report::camera(cameras.len())),
            Err(error) => mind::println!("SKELETON: CAMERA DID NOT ANSWER: {:?}", error),
        }
    }
    // As a recorder starts a worker: a second program, given copies of what this one was lent and nothing else.
    if mode == Mode::Pass {
        match pass(seconds) {
            Ok((names, pid)) => mind::println!("{}", report::passed(&names, pid)),
            Err(error) => mind::println!("SKELETON: THE SECOND PROGRAM DID NOT START: {:?}", error),
        }
    }
    // A kill (Esc or Ctrl+C in the console, `kill PID`) ends the program between two lines, with no notice to it.
    for tick in 1..=seconds {
        let due = report::due(start, tick);
        while let Some(ms) = report::wait_ms(monotonic_ns(), due) { mind::time::sleep(ms); }
        mind::println!("SKELETON: TICK {} OF {} AT {} MS", tick, seconds, (monotonic_ns() - start) / 1_000_000);
    }
    mind::println!("SKELETON: ENDED AFTER {} MS", (monotonic_ns() - start) / 1_000_000);
}

// Starts `skeleton --passed SECONDS` with a copy of each grant this program holds of the three it asks for; the loader
// takes only the launch slots, and the second program gets nothing else from this one.
fn pass(seconds: u32) -> Result<(Vec<&'static str>, u64), mind::Error> {
    let to = |error: loader::Error| mind::Error::Other(error as usize);
    let session = loader::begin(Endpoint::LOADER, "skeleton", &format!("{} {}", report::PASSED, seconds))?.map_err(to)?;
    let mut names = Vec::new();
    for (slot, name) in [(SLOT_SYSINFO, "SYSINFO"), (SLOT_NETWORK, "NETWORK"), (SLOT_CAMERA, "CAMERA")] {
        if mind::dev::cap_info(slot).0 == 0 { continue; }
        if let Err(error) = loader::grant(Endpoint::LOADER, session, slot as u8, slot).and_then(|r| r.map_err(to)) {
            let _ = loader::abort(Endpoint::LOADER, session);
            return Err(error);
        }
        names.push(name);
    }
    loader::commit(Endpoint::LOADER, session)?.map_err(to).map(|pid| (names, pid))
}
