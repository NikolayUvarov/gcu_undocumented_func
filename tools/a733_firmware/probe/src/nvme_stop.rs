// The A733's SSD stopped at ExitBootServices (205-PRT-0023; KRN's preferred handoff, 2026-12-16): normal shutdown, then CC.EN = 0.

/// The fixed handoff the kernel's 205-KRN-0375 also checks: DBI, the CFG0 window to 01:00.0, the firmware's BAR0.
pub const DBI_LINK: u32 = 0x0640_0E0C;
pub const CFG: u32 = 0x2000_0000;
pub const BAR: u32 = 0x2210_0000;
pub const ID: u32 = 0x5765_10EC;
pub const CLASS: u32 = 0x01_0802;

const CAP: u32 = 0x00;
const CC: u32 = 0x14;
const CSTS: u32 = 0x1C;
const CC_EN: u32 = 1;
const CC_SHN: u32 = 3 << 14;
const SHN_NORMAL: u32 = 1 << 14;
const RDY: u32 = 1;
const CFS: u32 = 1 << 1;
const SHST: u32 = 3 << 2;
const SHST_DONE: u32 = 2 << 2;

/// Registers and the counter, as the firmware sees them before ExitBootServices returns.
pub trait Regs {
    fn read(&mut self, at: u32) -> u32;
    fn write(&mut self, at: u32, value: u32);
    /// Microseconds since an arbitrary start.
    fn now_us(&mut self) -> u64;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The link is down or 01:00.0 is not the firmware's SSD at its BAR: nothing written.
    NotOurs(&'static str),
    /// Already disabled and not ready: nothing written.
    AlreadyIdle { cc: u32, csts: u32 },
    /// A fatal status or an unreadable controller: nothing written; the kernel refuses it as before.
    Refused { cc: u32, csts: u32 },
    /// Shut down (or not confirmed within the bound) and disabled; the times in ms.
    Stopped { shutdown_confirmed: bool, shutdown_ms: u32, disable_ms: u32, csts: u32 },
    /// CC.EN cleared but RDY still set at CAP.TO: the kernel will find it enabled and refuse.
    NotReady { csts: u32 },
}

fn wait(r: &mut impl Regs, limit_us: u64, mut done: impl FnMut(u32) -> bool) -> (bool, u32, u32) {
    let start = r.now_us();
    loop {
        let csts = r.read(BAR + CSTS);
        let spent = r.now_us().saturating_sub(start);
        if done(csts) { return (true, (spent / 1000) as u32, csts); }
        if spent >= limit_us { return (false, (spent / 1000) as u32, csts); }
    }
}

/// Checks the tuple, then CC.SHN = normal until CSTS.SHST is complete, then CC.EN = 0 until RDY = 0, each within CAP.TO.
pub fn stop(r: &mut impl Regs) -> Outcome {
    let link = r.read(DBI_LINK);
    if link == u32::MAX || link & 3 != 3 { return Outcome::NotOurs("LINK"); }
    if r.read(CFG) != ID || r.read(CFG + 8) >> 8 != CLASS { return Outcome::NotOurs("ID"); }
    if r.read(CFG + 0x10) != BAR | 4 || r.read(CFG + 0x14) != 0 { return Outcome::NotOurs("BAR"); }
    if r.read(CFG + 4) & 2 == 0 { return Outcome::NotOurs("DECODE"); }
    let (cap, cc, csts) = (r.read(BAR + CAP), r.read(BAR + CC), r.read(BAR + CSTS));
    if cap == u32::MAX || cc == u32::MAX || csts == u32::MAX || csts & CFS != 0 { return Outcome::Refused { cc, csts }; }
    if cc & CC_EN == 0 && csts & RDY == 0 { return Outcome::AlreadyIdle { cc, csts }; }
    // CAP.TO is in 500 ms units; at least one unit.
    let limit_us = (((cap >> 24) & 0xFF).max(1) as u64) * 500_000;
    r.write(BAR + CC, cc & !CC_SHN | SHN_NORMAL);
    let (shutdown_confirmed, shutdown_ms, _) = wait(r, limit_us, |s| s & SHST == SHST_DONE);
    let now = r.read(BAR + CC);
    r.write(BAR + CC, now & !(CC_EN | CC_SHN));
    let (ready_cleared, disable_ms, csts) = wait(r, limit_us, |s| s & RDY == 0);
    if !ready_cleared { return Outcome::NotReady { csts }; }
    Outcome::Stopped { shutdown_confirmed, shutdown_ms, disable_ms, csts }
}
