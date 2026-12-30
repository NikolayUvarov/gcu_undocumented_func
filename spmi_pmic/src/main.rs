#![no_std]
#![no_main]
// Ring 3 service that owns the POCO C40's PMIC arbiter (100005-MOB-0030; init's grants: 100005-KRN-0361): Qualcomm's
// SPMI arbiter version 5 in front of the PM6125. It serves idl/pmic.wit 1.2 to clients init badges; each badge allows
// only its registers (common/jr510_pmic.rs), and a request outside them is refused before any register is touched.
// SLOT_DEV0: the arbiter's core (its channel map); SLOT_DEV1: the read-write channels; SLOT_OBSERVER: execution
// environment 0's observer channels. The interrupt and configuration ranges are lent to no one: commands are polled.
// Argument: the arbiter's compatible string.
use mind::abi::{BootInfo, CAP_KIND_MMIO, SLOT_DEV0, SLOT_DEV1, SLOT_IRQ};
use mind::dev::{cap_info, Mmio};
use mind::idl::{pmic, wire};
use mind::ipc::Endpoint;

#[path = "../../common/jr510_pmic.rs"]
mod jr510_pmic;
mod serve;
mod off;

fn wait_ms(ms: usize) {
    let start = mind::time::monotonic_ns();
    while mind::time::monotonic_ns().saturating_sub(start) < ms as u64 * 1_000_000 {
        mind::time::sleep(1);
    }
}
mod spmi;
mod pll;

use spmi::{Arbiter, Fault, Region};

const TAG: &str = "[SPMI_PMIC]";
const COMPATIBLE: &str = "qcom,spmi-pmic-arb";
/// The observer channels' window, in the slot an interrupt would have (none is lent).
const SLOT_OBSERVER: usize = SLOT_IRQ;
const RECEIVED: usize = 9;

struct Regs { core: Mmio, channels: Mmio, observer: Mmio }
impl Regs {
    fn of(&self, region: Region) -> &Mmio { match region { Region::Core => &self.core, Region::Channels => &self.channels, Region::Observer => &self.observer } }
}
impl spmi::Bus for Regs {
    fn read(&mut self, region: Region, offset: usize) -> u32 { let r = self.of(region); if offset + 4 <= r.len() { r.read32(offset) } else { 0 } }
    fn write(&mut self, region: Region, offset: usize, value: u32) { if region != Region::Core { let r = self.of(region); if offset + 4 <= r.len() { r.write32(offset, value) } } }
    fn len(&self, region: Region) -> usize { self.of(region).len() }
}

fn error(e: serve::Error) -> pmic::Error {
    match e { serve::Error::Denied => pmic::Error::Denied, serve::Error::NoChannel => pmic::Error::NoChannel, serve::Error::Timeout => pmic::Error::Timeout, serve::Error::Failed => pmic::Error::Failed }
}

fn arm_power(arbiter: &mut Arbiter<Regs>) -> bool {
    let action = off::long_power(&mut off::Pmic(arbiter, wait_ms));
    mind::println!("{} PM6125 LONG POWER SHUTDOWN {:?}, PS_HOLD {:?}, KEY {:?}", TAG, action, arbiter.read(0, 0x85a), arbiter.read(0, 0x842));
    action == Ok(off::KeyAction::Held)
}

fn log_actions(arbiter: &mut Arbiter<Regs>) {
    mind::println!("{} PM6125 PS_HOLD {:?} ENABLE {:?} TRIGGERS {:?}", TAG, arbiter.read(0, 0x85a), arbiter.read(0, 0x85b), arbiter.read(0, 0x880));
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("spmi_pmic — the service that owns a phone's PMIC arbiter (the POCO C40's PM6125 over Qualcomm's SPMI arbiter v5): each client reads or writes only the registers its badge allows.\nUsage: started by init with the arbiter's compatible string.");
    let compatible = mind::process::args_str().split_whitespace().find(|w| w.contains(',')).unwrap_or("");
    if compatible != COMPATIBLE { mind::println!("{} {} IS NO ARBITER THIS SERVICE OWNS: NOT DRIVEN", TAG, if compatible.is_empty() { "NO COMPATIBLE STRING" } else { compatible }); return; }
    if [SLOT_DEV0, SLOT_DEV1, SLOT_OBSERVER].iter().any(|&s| cap_info(s).0 != CAP_KIND_MMIO) { mind::println!("{} THE ARBITER'S CORE, CHANNELS OR OBSERVER CHANNELS NOT LENT", TAG); return; }
    let (Ok(core), Ok(channels), Ok(observer)) = (Mmio::map(SLOT_DEV0), Mmio::map(SLOT_DEV1), Mmio::map(SLOT_OBSERVER)) else { mind::println!("{} ITS REGISTERS NOT MAPPED", TAG); return };
    let (rw, obs) = (channels.len(), observer.len());
    let mut arbiter = match Arbiter::new(Regs { core, channels, observer }) {
        Ok(arbiter) => arbiter,
        Err(Fault::Version(v)) => { mind::println!("{} THE ARBITER'S VERSION IS {:#010x}, NOT VERSION 5'S: NOT DRIVEN", TAG, v); return }
        Err(e) => { mind::println!("{} THE ARBITER NOT READ: {:?}", TAG, e); return }
    };
    mind::println!("{} SPMI ARBITER VERSION {:#010x}: {} CHANNELS, {} MAPPED; {} KIB OF READ-WRITE CHANNELS, {} KIB OF OBSERVER CHANNELS; SERVING pmic.wit 1.2 BY BADGE",
        TAG, arbiter.version, arbiter.channels, arbiter.mapped, rw / 1024, obs / 1024);
    mind::println!("{} PM6125 PON {:?} WARM {:?} POFF {:?} SEQ {:?} TRIGGERS {:?}", TAG, arbiter.read(0, 0x8c0), arbiter.read(0, 0x8c2), arbiter.read(0, 0x8c5), arbiter.read(0, 0x8c7), arbiter.read(0, 0x880));
    mind::println!("{} PM6125 POWER TIMERS {:?} {:?}, POWER+VOL DOWN {:?} {:?}", TAG, arbiter.read(0, 0x840), arbiter.read(0, 0x841), arbiter.read(0, 0x848), arbiter.read(0, 0x849));
    let mut pending = arm_power(&mut arbiter);
    let mut probe = pll::Probe::new();
    let diagnostic = matches!(option_env!("MIND_POCO_PLL_OBSERVER"), Some("frost-ldo"))
        && option_env!("MIND_POCO_DSI_VOTE") == Some("frost-dsi")
        && option_env!("MIND_POCO_WCN_STATION") == Some("1")
        && option_env!("MIND_POCO_USB_NET") == Some("1");
    let mut refused = 0u32;
    loop {
        // Requests are checked against idl/pmic.wit before they are served (MC-2.4), then against the badge.
        let Ok(request) = Endpoint::SERVICE.recv(RECEIVED) else { continue };
        let badge = request.badge;
        let mut said = |what: &str, slave: u8, address: u16| {
            refused += 1;
            if refused.is_power_of_two() { mind::println!("{} {} OF SLAVE {} {:#06x} REFUSED TO PID {} (BADGE {}): NOT ITS REGISTER ({} REFUSED SO FAR)", TAG, what, slave, address, request.sender, badge, refused); }
        };
        let _ = match pmic::decode(&request, RECEIVED) {
            Ok((pmic::Request::PrepareOff, call)) => {
                let result = off::prepare(&mut off::Pmic(&mut arbiter, wait_ms), badge, request.sender);
                mind::println!("{} PM6125 PREPARE SHUTDOWN: {:?}", TAG, result);
                let reply = pmic::reply_prepare_off(call, result.as_ref().map(|_| ()).map_err(|e| error(*e)));
                match result {
                    Ok(prepared) if reply.is_err() => {
                        let restored = prepared.restore(&mut off::Pmic(&mut arbiter, wait_ms));
                        mind::println!("{} PM6125 LOST INIT REPLY, RESTORE {:?}", TAG, restored);
                        log_actions(&mut arbiter);
                    }
                    Err(e) if e != serve::Error::Denied => log_actions(&mut arbiter),
                    _ => {}
                }
                reply
            }
            Ok((pmic::Request::Ranges, call)) => {
                let mut list = [pmic::Range { slave: 0, base: 0, length: 0, write: false }; 4];
                let grants = jr510_pmic::grants(badge);
                for (out, g) in list.iter_mut().zip(grants) { *out = pmic::Range { slave: g.slave, base: g.base, length: g.length, write: !g.writes.is_empty() }; }
                pmic::reply_ranges(call, &list[..grants.len().min(4)])
            }
            Ok((pmic::Request::Read { slave, address }, call)) => {
                let result = serve::read(&mut arbiter, badge, slave, address);
                if result == Err(serve::Error::Denied) { said("A READ", slave, address); }
                let reply = pmic::reply_read(call, result.map_err(error));
                if pending && off::released(badge, slave, address, result) {
                    pending = arm_power(&mut arbiter);
                }
                reply
            }
            Ok((pmic::Request::Write { slave, address, value }, call)) => {
                let result = serve::write(&mut arbiter, badge, slave, address, value);
                match result {
                    Err(serve::Error::Denied) => said("A WRITE", slave, address),
                    _ => mind::println!("{} SLAVE {} {:#06x} := {:#04x} BY PID {} (BADGE {}): {:?}", TAG, slave, address, value, request.sender, badge, result),
                }
                pmic::reply_write(call, result.map_err(error))
            }
            Err(reason) if request.is_call => wire::reject(reason),
            Err(_) => Ok(()),
        };
        if diagnostic && probe.active() {
            let ms = mind::time::uptime_ms();
            if let Some(result) = probe.sample(ms, |addr| arbiter.read(1, addr).ok()) {
                match result {
                    Ok([a, b, c, d]) => mind::println!("{} PLL SAMPLE {} L12/L2/L3/L18 {:08x} {:08x} {:08x} {:08x}", TAG, ms, a, b, c, d),
                    Err(addr) => mind::println!("{} PLL SAMPLE STOP AT {:#06x}", TAG, addr),
                }
            }
        }
    }
}
