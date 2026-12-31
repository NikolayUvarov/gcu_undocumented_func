#![no_std]
#![no_main]
// Ring 3 driver of the Orange Pi Zero 3's AXP313A PMIC (100004-MOB-0007; init's grants: 100004-KRN-0366), read only:
// at start it reads the chip's version and its five rails and logs them, then serves idl/pmic.wit 1.2 to clients init
// badges, reads only. SLOT_DEV0: sunxi_i2c's client, badged for 0x36 on R_I2C with a `read` access, so the bus itself
// refuses any write to the chip (common/sunxi_i2c_clients.rs). Argument: the chip's compatible string.
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, SLOT_DEV0};
use mind::dev::cap_info;
use mind::idl::{i2c, pmic, wire};
use mind::ipc::Endpoint;

mod axp313;

const TAG: &str = "[AXP_PMIC]";
const COMPATIBLE: &str = "x-powers,axp313a";
const ADDRESS: u8 = 0x36;
/// The one badge that may read the chip through pmic.wit; init mints none yet.
const BADGE_READ: u16 = 1;
const RECEIVED: usize = 9;

#[derive(Debug)]
enum Fault { Bus(i2c::Error), Call }

struct Client;
impl axp313::Bus for Client {
    type Error = Fault;
    fn read(&mut self, register: u8, out: &mut [u8]) -> Result<(), Fault> {
        match i2c::transfer(Endpoint(SLOT_DEV0), ADDRESS, &[register], out.len() as u8, out) {
            Ok(Ok(n)) if n == out.len() => Ok(()),
            Ok(Ok(_)) => Err(Fault::Bus(i2c::Error::Bus)),
            Ok(Err(e)) => Err(Fault::Bus(e)),
            Err(_) => Err(Fault::Call),
        }
    }
}

fn pmic_error(f: Fault) -> pmic::Error { match f { Fault::Bus(i2c::Error::Denied) => pmic::Error::Denied, Fault::Bus(i2c::Error::Timeout) => pmic::Error::Timeout, _ => pmic::Error::Failed } }

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("axp_pmic — driver of the Orange Pi Zero 3's AXP313A PMIC, read only: its version and rails logged at start, its registers to clients init badges over idl/pmic.wit.\nUsage: started by init with the chip's compatible string and an I2C client in SLOT_DEV0.");
    let compatible = mind::process::args_str().split_whitespace().find(|w| w.contains(',')).unwrap_or("");
    if compatible != COMPATIBLE { mind::println!("{} {} IS NO PMIC THIS DRIVER READS: NOT DRIVEN", TAG, if compatible.is_empty() { "NO COMPATIBLE STRING" } else { compatible }); return; }
    if cap_info(SLOT_DEV0).0 != CAP_KIND_ENDPOINT { mind::println!("{} NO CLIENT OF THE I2C BUS IN SLOT_DEV0", TAG); return; }
    match i2c::info(Endpoint(SLOT_DEV0)) {
        Ok(Ok(b)) => mind::println!("{} ON THE I2C BUS AT {:#x}, {} HZ: ADDRESSES {:#04x}-{:#04x}, {}", TAG, b.base, b.hz, b.first, b.last, if b.write { "READ-WRITE" } else { "READ ONLY" }),
        other => { mind::println!("{} THE I2C BUS REFUSED ITS INFO ({:?}): NOT DRIVEN", TAG, other.map(|r| r.err())); return }
    }
    let started = mind::time::monotonic_ns();
    match axp313::read(&mut Client) {
        Ok(r) => {
            let us = (mind::time::monotonic_ns() - started) / 1000;
            mind::println!("{} VERSION {:#04x} ({}); OUTPUTS {:#04x}; READ IN {} US", TAG, r.version, axp313::chip(r.version).unwrap_or("NOT AN AXP313A'S"), r.outputs, us);
            let mut line = mind::util::FixedBuf::<256>::new();
            for x in r.rails {
                let _ = match x.millivolts {
                    Some(mv) => core::fmt::Write::write_fmt(&mut line, format_args!(" {} {}.{:03} V {}", x.rail.name(), mv / 1000, mv % 1000, if x.on { "ON;" } else { "OFF;" })),
                    None => core::fmt::Write::write_fmt(&mut line, format_args!(" {} SELECTOR {:#04x} PAST ITS STEPS {}", x.rail.name(), x.selector, if x.on { "ON;" } else { "OFF;" })),
                };
            }
            mind::println!("{} RAILS:{}", TAG, line.as_str());
        }
        Err(e) => mind::println!("{} THE CHIP NOT READ: {:?}", TAG, e),
    }
    mind::println!("{} SERVING pmic.wit 1.2 BY BADGE, READS ONLY: SLAVE {:#04x}, REGISTERS 0x00-{:#04x}", TAG, ADDRESS, axp313::REGISTERS - 1);
    let mut refused = 0u32;
    loop {
        // Requests are checked against idl/pmic.wit before they are served (MC-2.4), then against the badge.
        let Ok(request) = Endpoint::SERVICE.recv(RECEIVED) else { continue };
        let allowed = request.badge == BADGE_READ;
        let mut said = |what: &str| { refused += 1; if refused.is_power_of_two() { mind::println!("{} {} REFUSED TO PID {} (BADGE {}) ({} REFUSED SO FAR)", TAG, what, request.sender, request.badge, refused); } };
        let _ = match pmic::decode(&request, RECEIVED) {
            Ok((pmic::Request::Ranges, call)) => {
                let range = [pmic::Range { slave: ADDRESS, base: 0, length: axp313::REGISTERS, write: false }];
                pmic::reply_ranges(call, if allowed { &range } else { &[] })
            }
            Ok((pmic::Request::Read { slave, address }, call)) => {
                if !allowed || slave != ADDRESS || address >= axp313::REGISTERS { said("A READ"); pmic::reply_read(call, Err(pmic::Error::Denied)) } else {
                    let mut v = [0u8; 1];
                    pmic::reply_read(call, axp313::Bus::read(&mut Client, address as u8, &mut v).map(|_| v[0]).map_err(pmic_error))
                }
            }
            Ok((pmic::Request::PrepareOff, call)) => pmic::reply_prepare_off(call, Err(pmic::Error::Denied)),
            Ok((pmic::Request::Write { .. }, call)) => { said("A WRITE"); pmic::reply_write(call, Err(pmic::Error::Denied)) }
            Err(reason) if request.is_call => wire::reject(reason),
            Err(_) => Ok(()),
        };
    }
}
