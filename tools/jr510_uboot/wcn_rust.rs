//! The POCO C40 W7 bench runs the MIND driver against the physical radio, before EFI.
#![no_std]
#![allow(dead_code)]
#[path = "../../qcom_ipc/src/shm.rs"]
pub mod shm;
#[path = "../../qcom_ipc/src/qrtr.rs"]
pub mod qrtr;
#[path = "../../qcom_ipc/src/qmi.rs"]
pub mod qmi;
#[path = "../../qcom_ipc/src/rpm.rs"]
pub mod rpm;
#[path = "../../qcom_ipc/src/glink.rs"]
pub mod glink;
#[path = "../../qcom_ipc/src/glink_rpm.rs"]
pub mod glink_rpm;
#[path = "../../wcn_wifi/src/power.rs"]
mod power;
#[path = "../../qcom_ipc/src/rmtfs.rs"]
pub mod rmtfs;
#[path = "../../qcom_ipc/src/tftp.rs"]
pub mod tftp;
#[path = "../../qcom_ipc/src/servloc.rs"]
pub mod servloc;
#[path = "../../qcom_ipc/src/smem.rs"]
pub mod smem;
#[path = "../../qcom_ipc/src/glink_smem.rs"]
pub mod glink_smem;
#[path = "../../qcom_ipc/src/smp2p.rs"]
pub mod smp2p;
#[path = "../../wcn_wifi/src/replies.rs"]
mod replies;
#[path = "../../wcn_wifi/src/services.rs"]
mod services;
#[path = "../../wcn_wifi/src/firmware.rs"]
mod firmware;
#[path = "../../libmind/src/sha256.rs"]
mod sha256;
mod wcn_modem;
mod qcom_ipc {
    pub use crate::{qmi, qrtr, shm, rpm, glink, glink_rpm, rmtfs, tftp, servloc};
}
mod jr510 {
    pub const WLAN_MSA_BASE: usize = 0x88700000;
    pub const WLAN_MSA_SIZE: usize = 0x200000;
}
#[path = "../../wcn_wifi/src/wlfw.rs"]
mod wlfw;
#[path = "../../wcn_wifi/src/ce.rs"]
mod ce;
#[path = "../../wcn_wifi/src/htc.rs"]
mod htc;
#[path = "../../wcn_wifi/src/wmi_htt.rs"]
mod wmi_htt;
#[path = "../../wcn_wifi/src/startup.rs"]
mod startup;

use core::cell::Cell;
use startup::{Pool, Startup, State};

const BASE: usize = 0xb7000000;
const LINE: usize = 64;
extern "C" {
    fn probe_timer() -> usize;
    fn probe_delay();
    fn probe_rpm_read(at: usize) -> u32;
    fn probe_rpm_write(at: usize, val: u32);
    fn probe_rpm_kick();
    fn probe_wait();
    fn probe_reg_read(offset: usize) -> u32;
    fn probe_reg_write(offset: usize, value: u32);
    fn probe_sync(start: usize, end: usize, write: u32);
    fn probe_report(stage: u32, ready: u32, htt: u32, count: u32, code: u32);
    fn probe_halt() -> !;
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { probe_halt() }
}

struct Registers;

impl ce::CeBus for Registers {
    fn read32(&self, at: usize) -> u32 {
        assert!((ce::CE0_BASE..ce::CE0_BASE + 5 * ce::CE_STRIDE).contains(&at) && at % 4 == 0);
        unsafe { probe_reg_read(at) }
    }

    fn write32(&mut self, at: usize, value: u32) {
        assert!((ce::CE0_BASE..ce::CE0_BASE + 5 * ce::CE_STRIDE).contains(&at) && at % 4 == 0);
        unsafe { probe_reg_write(at, value) }
    }
}

// The MIND grant is uncached. U-Boot needs cache maintenance when ownership changes.
struct Buffers {
    dirty: Cell<(usize, usize)>,
    cached: Cell<usize>,
}

impl Pool for Buffers {
    fn base(&self) -> u64 { BASE as u64 }
    fn len(&self) -> usize { startup::SURVEY_POOL_SIZE }
    fn load(&self, at: usize) -> u32 {
        assert!(at < self.len() && at % 4 == 0 && self.dirty.get().1 == 0);
        let line = at & !(LINE - 1);
        if self.cached.get() != line {
            unsafe { probe_sync(BASE + line, BASE + line + LINE, 0) };
            self.cached.set(line);
        }
        unsafe { core::ptr::read_volatile((BASE + at) as *const u32) }
    }
    fn store(&mut self, at: usize, value: u32) {
        assert!(at < self.len() && at % 4 == 0);
        let (lo, hi) = self.dirty.get();
        self.dirty.set((lo.min(at & !(LINE - 1)), hi.max((at & !(LINE - 1)) + LINE)));
        unsafe { core::ptr::write_volatile((BASE + at) as *mut u32, value) }
    }
    fn barrier(&self) {
        let (lo, hi) = self.dirty.replace((usize::MAX, 0));
        if hi != 0 {
            unsafe { probe_sync(BASE + lo, BASE + hi, 1) };
        }
        self.cached.set(usize::MAX);
        unsafe { core::arch::asm!("dsb sy", options(nostack, preserves_flags)) }
    }
}

static mut DRIVER: Startup = Startup::new();

// The board calls this once, with an exclusive pool held through reset and the DMS address.
#[no_mangle]
pub unsafe extern "C" fn jr510_w7(pool: usize, bytes: usize, mac: *const [u8; 6]) -> i32 {
    if pool != BASE || bytes != startup::SURVEY_POOL_SIZE || mac.is_null() {
        return -1;
    }
    let mut memory = Buffers { dirty: Cell::new((usize::MAX, 0)), cached: Cell::new(usize::MAX) };
    let io = &mut Registers;
    let s = &mut *core::ptr::addr_of_mut!(DRIVER);
    let start = probe_timer();
    let mut stage = 1;
    let result = (|| {
        s.start(io, &mut memory, *mac, start)?;
        loop {
            let now = probe_timer();
            if now.wrapping_sub(start) >= 15000 {
                return Err(startup::Error::Timeout);
            }
            match s.poll(io, &mut memory, now) {
                State::Ready => {
                    stage = 2;
                    s.survey(io, &mut memory, now)?;
                }
                State::SurveyDone => return Ok(()),
                State::Running => probe_delay(),
                State::Failed(e) => return Err(e),
                State::Idle => return Err(startup::Error::Protocol),
            }
        }
    })();
    let (major, minor) = s.radio.htt_version;
    probe_report(stage, s.radio.ready as u32, major as u32 * 1000 + minor as u32,
                 s.radio.heard().len() as u32, result.err().map_or(0, |e| 1 + e as u32));
    if result.is_ok() { 0 } else { -1 }
}


struct RpmRam;
struct Bell;

impl shm::Shared for RpmRam {
    fn len(&self) -> usize { 0x7000 }
    fn read32(&self, at: usize) -> u32 {
        assert!(at % 4 == 0 && ((0x200..0x1000).contains(&at) || (0x6f00..0x7000).contains(&at)));
        unsafe { probe_rpm_read(at) }
    }
    fn write32(&mut self, at: usize, val: u32) {
        assert!(at % 4 == 0 && ((0x204..0x900).contains(&at) || at == 0x900));
        unsafe { probe_rpm_write(at, val) }
    }
}

impl shm::Doorbell for Bell {
    fn ring(&mut self) { unsafe { probe_rpm_kick() } }
}

#[no_mangle]
pub extern "C" fn jr510_w4() -> u32 {
    use power::Error;
    match power::start(RpmRam, Bell, || unsafe { probe_wait() }) {
        Ok(9) => 0,
        Ok(_) => 1,
        Err(Error::Layout) => 2,
        Err(Error::NotFresh) => 3,
        Err(Error::Protocol) => 4,
        Err(Error::OpenTimeout) => 5,
        Err(Error::Transport(id)) => 10 + id,
        Err(Error::Refused(id)) => 20 + id,
        Err(Error::UnexpectedReply(id)) => 30 + id,
        Err(Error::Timeout(id)) => 40 + id,
    }
}
