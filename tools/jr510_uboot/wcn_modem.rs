//! Pre-EFI adapter for the phone's W5 and W6 state machines. No disk access.
use core::mem::MaybeUninit;
use crate::*;
use crate::glink::{Error as GlinkError, Event as GlinkEvent, Glink, JR510_IPCRTR_INTENTS};
use crate::shm::{Doorbell, Shared};
use crate::smem::{Smem, TcsrMutex};
use crate::smp2p::Smp2p;
use crate::qrtr::RxEvent;
use crate::servloc::ServLoc;
use crate::tftp::TftpServer;
use crate::wlfw::{Stage as WlfwStage, WlfwClient};
use crate::jr510::{WLAN_MSA_BASE, WLAN_MSA_SIZE};

const FIRMWARE_VFS_PREFIX: &str = "data/firmware/qcom/jr510/";
const TCSR_SMEM_LOCK_OFFSET: usize = 12;
const TCSR_AP_PROC_ID: u32 = 1;
const APCS_BIT_MPSS_SMP2P: u32 = 2;
const APCS_BIT_MPSS_GLINK: u32 = 0;
const TRANSFER: usize = 0xb4000000;
const TAG: &str = "WCN Rust:";

extern "C" {
    fn probe_bytes(ptr: *const u8, len: usize);
    fn probe_share_read(lock: bool, at: usize) -> u32;
    fn probe_share_write(lock: bool, at: usize, value: u32);
    fn probe_ring(bit: u32);
}

struct Trace;
impl core::fmt::Write for Trace {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        unsafe { probe_bytes(s.as_ptr(), s.len()) }
        Ok(())
    }
}

macro_rules! report {
    ($($args:tt)*) => {{
        use core::fmt::Write;
        let _ = writeln!(Trace, $($args)*);
    }}
}

struct MmioShared(bool);
impl Shared for MmioShared {
    fn len(&self) -> usize { if self.0 { 0x1000 } else { 0x200000 } }
    fn read32(&self, at: usize) -> u32 {
        assert!(at % 4 == 0 && if self.0 { at == 12 } else { at < self.len() });
        unsafe { probe_share_read(self.0, at) }
    }
    fn write32(&mut self, at: usize, value: u32) {
        assert!(at % 4 == 0 && if self.0 { at == 12 && value <= 1 } else { (0x153000..0x1cf000).contains(&at) });
        unsafe { probe_share_write(self.0, at, value) }
    }
}

struct MmioBell<'a> { apcs: &'a (), bit: u32 }
impl Doorbell for MmioBell<'_> {
    fn ring(&mut self) {
        assert!(matches!(self.bit, 0 | 2));
        unsafe { probe_ring(self.bit) }
    }
}

struct Window;

impl rmtfs::Window for Window {
    fn base(&self) -> u64 { TRANSFER as u64 }
    fn len(&self) -> usize { rmtfs::BYTES }
    fn read(&self, off: usize, out: &mut [u8]) {
        assert!(off % LINE == 0 && out.len() % LINE == 0 && off <= self.len() && out.len() <= self.len() - off);
        unsafe {
            probe_sync(TRANSFER + off, TRANSFER + off + out.len(), 0);
            for (i, word) in out.chunks_exact_mut(4).enumerate() {
                word.copy_from_slice(&core::ptr::read_volatile((TRANSFER + off + 4*i) as *const u32).to_le_bytes());
            }
        }
    }
    fn write(&mut self, off: usize, input: &[u8]) {
        assert!(off % LINE == 0 && input.len() % LINE == 0 && off <= self.len() && input.len() <= self.len() - off);
        unsafe {
            for (i, word) in input.chunks_exact(4).enumerate() {
                core::ptr::write_volatile((TRANSFER + off + 4*i) as *mut u32, u32::from_le_bytes(word.try_into().unwrap()));
            }
            probe_sync(TRANSFER + off, TRANSFER + off + input.len(), 1);
        }
    }
}

struct CeDevice { io: Registers, memory: Buffers }
impl CeDevice {
    fn open() -> Option<Self> {
        Some(Self {
            io: Registers,
            memory: Buffers { dirty: Cell::new((usize::MAX, 0)), cached: Cell::new(usize::MAX) },
        })
    }
}

fn now() -> usize { unsafe { probe_timer() } }
fn sleep(n: usize) { for _ in 0..n { unsafe { probe_wait() } } }

// The C board admits a single snapshot run with disjoint reserved scratch ranges.
#[no_mangle]
pub unsafe extern "C" fn jr510_modem() -> i32 {
    let cache = core::slice::from_raw_parts_mut(0xb5000000 as *mut u8, firmware::BYTES);
    let snapshot = core::slice::from_raw_parts(0xb3500000 as *const u8, 2 * rmtfs::BYTES);
    let copy = core::slice::from_raw_parts_mut(0xb5400000 as *mut u8, 2 * rmtfs::BYTES);
    let Ok(store) = firmware::Store::load(cache, |name, out| {
        let at = match name {
            firmware::DSP => 0xb3000000usize,
            firmware::BOARD => 0xb3400000usize,
            _ => return Err(firmware::Error::Open),
        };
        out.copy_from_slice(core::slice::from_raw_parts(at as *const u8, out.len()));
        Ok(())
    }) else { report!("WCN Rust: firmware rejected"); return -1; };
    let Some(mut storage) = rmtfs::Storage::jr510_mpss(snapshot, copy, Window) else { return -1; };
    let Ok(services) = services::Services::new(Some(&mut storage)) else { return -1; };
    let mut complete = false;
    run(store, services, &mut complete);
    if complete { 0 } else { -1 }
}

include!(env!("JR510_SERVICE_LOOP"));

