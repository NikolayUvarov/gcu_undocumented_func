// An NVMe controller the firmware left enabled, stopped before the handover (205-PRT-0023; KRN's preferred handoff, 2026-12-16).
// Normal shutdown until CSTS.SHST is complete, then CC.EN and CC.SHN cleared until CSTS.RDY is 0, each within CAP.TO.

const CAP: u32 = 0x00; // its low word: CAP.TO in bits 31:24, in 500 ms units
const CC: u32 = 0x14;
const CSTS: u32 = 0x1C;
const CC_EN: u32 = 1;
const CC_SHN: u32 = 3 << 14;
const SHN_NORMAL: u32 = 1 << 14;
const RDY: u32 = 1;
const CFS: u32 = 1 << 1;
const SHST: u32 = 3 << 2;
const SHST_DONE: u32 = 2 << 2;
/// Between two reads of CSTS.
pub const STEP_US: u32 = 100;

/// A controller's registers in its BAR 0, and a pause.
pub trait Regs {
    fn read(&mut self, offset: u32) -> Option<u32>;
    fn write(&mut self, offset: u32, value: u32) -> Option<()>;
    fn pause(&mut self, us: u32);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Disabled and not ready already: nothing written.
    Idle { cc: u32, csts: u32 },
    /// Unreadable, or in a fatal state: nothing written; the kernel refuses it as before.
    Refused { cc: u32, csts: u32 },
    /// A register access failed during the stop.
    Failed { at: u32 },
    /// Shut down (confirmed or not within the bound) and disabled; the times in ms, then CC and CSTS as left.
    Stopped { shutdown_confirmed: bool, shutdown_ms: u32, disable_ms: u32, cc: u32, csts: u32 },
    /// CC.EN cleared but RDY still set at CAP.TO.
    StillReady { cc: u32, csts: u32 },
}

// Polls CSTS until `done`, within `limit_us`: Some((met, ms waited, CSTS)), None if a read failed.
fn wait(r: &mut impl Regs, limit_us: u64, done: impl Fn(u32) -> bool) -> Option<(bool, u32, u32)> {
    let mut spent = 0u64;
    loop {
        let csts = r.read(CSTS)?;
        if done(csts) || csts == u32::MAX { return Some((done(csts), (spent / 1000) as u32, csts)); }
        if spent >= limit_us { return Some((false, (spent / 1000) as u32, csts)); }
        r.pause(STEP_US);
        spent += STEP_US as u64;
    }
}

/// CC.SHN normal until CSTS.SHST is complete, then CC.EN and CC.SHN cleared until CSTS.RDY is 0, each within CAP.TO.
pub fn stop(r: &mut impl Regs) -> Outcome {
    let (Some(cap), Some(cc), Some(csts)) = (r.read(CAP), r.read(CC), r.read(CSTS)) else { return Outcome::Failed { at: CAP } };
    if cap == u32::MAX || cc == u32::MAX || csts == u32::MAX || csts & CFS != 0 { return Outcome::Refused { cc, csts }; }
    if cc & CC_EN == 0 && csts & RDY == 0 { return Outcome::Idle { cc, csts }; }
    let limit_us = (((cap >> 24) & 0xFF).max(1) as u64) * 500_000;
    if r.write(CC, cc & !CC_SHN | SHN_NORMAL).is_none() { return Outcome::Failed { at: CC }; }
    let Some((shutdown_confirmed, shutdown_ms, _)) = wait(r, limit_us, |s| s & SHST == SHST_DONE) else { return Outcome::Failed { at: CSTS } };
    let Some(now) = r.read(CC) else { return Outcome::Failed { at: CC } };
    if r.write(CC, now & !(CC_EN | CC_SHN)).is_none() { return Outcome::Failed { at: CC }; }
    let Some((cleared, disable_ms, csts)) = wait(r, limit_us, |s| s & RDY == 0) else { return Outcome::Failed { at: CSTS } };
    let cc = r.read(CC).unwrap_or(u32::MAX);
    if !cleared { return Outcome::StillReady { cc, csts }; }
    Outcome::Stopped { shutdown_confirmed, shutdown_ms, disable_ms, cc, csts }
}
