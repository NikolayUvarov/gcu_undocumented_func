#![no_std]
#![no_main]
// Ring 3 driver of a phone's keys on its PMIC (100005-DRV-0144): the POCO C40's PM6125, read through Qualcomm's SPMI
// arbiter version 5 and polled every POLL_MS, no interrupt bound. Volume up and down go to the focused task as their key
// codes (ABI 44), pressed, repeated while held and released; power, pressed briefly, is the attention key, which gives the
// focus back to its owner. SLOT_DEV0: the arbiter's core (its map of channels); SLOT_DEV1: the observer channels of
// execution environment 0. Reads only: no read-write channel is lent, so no PMIC register can change. SLOT_PRIV: the
// input privilege; without it the keys are only logged.
// Arguments: the arbiter's compatible string, then `slave=` (the PMIC's, 0), `pon=` (the PON block, 0x800) and
// `vol-up=` (the PMIC GPIO of volume up, 5); each has the POCO C40's value when absent.
use mind::abi::{input_event, BootInfo, CAP_KIND_INPUT, CAP_KIND_MMIO, KEY_VOLUME_DOWN, KEY_VOLUME_UP, SLOT_DEV0, SLOT_DEV1, SLOT_PRIV};
use mind::dev::{cap_info, input_key, Mmio};

mod args;
mod keys;
mod spmi;

use args::args;
use keys::{Key, Keys, Out, Sample};
use spmi::{Arbiter, Fault, Region};

const TAG: &str = "[PMIC_KEYS]";
const POLL_MS: usize = 20;

struct Regs { core: Mmio, observer: Mmio }
impl spmi::Bus for Regs {
    fn read(&mut self, region: Region, offset: usize) -> u32 { match region { Region::Core => self.core.read32(offset), Region::Observer => self.observer.read32(offset) } }
    fn write(&mut self, region: Region, offset: usize, value: u32) { if region == Region::Observer { self.observer.write32(offset, value) } }
}

fn name(key: Key) -> &'static str { match key { Key::Power => "POWER", Key::VolumeDown => "VOLUME DOWN", Key::VolumeUp => "VOLUME UP" } }

// A key's state as read, for the log.
fn state(level: Option<bool>) -> &'static str { match level { Some(true) => "PRESSED", Some(false) => "UP", None => "NOT READ" } }

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("pmic_keys — driver of a phone's keys on its PMIC (the POCO C40's PM6125 over the SPMI arbiter): volume up and down to the focused program, power as the attention key.\nUsage: started by init with the arbiter's compatible string and slave=, pon=, vol-up=.");
    let args = args(mind::process::args_str());
    if args.compatible != args::COMPATIBLE {
        mind::println!("{} {} IS NO SPMI ARBITER THIS DRIVER SERVES: NOT DRIVEN", TAG, if args.compatible.is_empty() { "NO COMPATIBLE STRING" } else { args.compatible });
        return;
    }
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO || cap_info(SLOT_DEV1).0 != CAP_KIND_MMIO { mind::println!("{} NO ARBITER CORE IN SLOT_DEV0 OR NO OBSERVER CHANNELS IN SLOT_DEV1", TAG); return; }
    let (Ok(core), Ok(observer)) = (Mmio::map(SLOT_DEV0), Mmio::map(SLOT_DEV1)) else { mind::println!("{} ITS REGISTERS NOT MAPPED", TAG); return };
    if core.len() < spmi::CORE_SPAN { mind::println!("{} THE ARBITER'S CORE IS {} BYTES, FEWER THAN THE {} IT READS", TAG, core.len(), spmi::CORE_SPAN); return; }
    let observer_len = observer.len();
    let mut arbiter = match Arbiter::new(Regs { core, observer }) {
        Ok(arbiter) => arbiter,
        Err(Fault::Version(v)) => { mind::println!("{} THE ARBITER'S VERSION IS {:#010x}, NOT VERSION 5'S: NOT DRIVEN", TAG, v); return }
        Err(e) => { mind::println!("{} THE ARBITER NOT READ: {:?}", TAG, e); return }
    };
    mind::println!("{} SPMI ARBITER VERSION {:#010x}: {} CHANNELS, {} MAPPED; PMIC SLAVE {}", TAG, arbiter.version, arbiter.channels, arbiter.mapped, args.slave);
    // Every channel read must lie in the observer window init lent.
    let fits = |channel: Option<usize>| channel.is_some_and(|c| (c + 1) * spmi::CHANNEL_STRIDE <= observer_len);
    let pon_channel = arbiter.channel(args.slave, (args.pon >> 8) as u8);
    if !fits(pon_channel) { mind::println!("{} NO CHANNEL OF THE PON BLOCK AT {:#06x} ({:?}) IN THE {} BYTES LENT: NOT DRIVEN", TAG, args.pon, pon_channel, observer_len); return; }
    match arbiter.read(args.slave, args.pon + keys::PON_TYPE) {
        Ok(keys::PON_TYPE_VALUE) => {}
        Ok(other) => { mind::println!("{} THE BLOCK AT {:#06x} IS OF TYPE {:#04x}, NOT PON'S: NOT DRIVEN", TAG, args.pon, other); return }
        Err(e) => { mind::println!("{} THE PON BLOCK NOT READ: {:?}: NOT DRIVEN", TAG, e); return }
    }
    // Volume up: a PMIC GPIO read only when it is an enabled input (this driver configures nothing).
    let up = args.vol_up.and_then(|n| {
        let base = keys::gpio(n);
        if !fits(arbiter.channel(args.slave, (base >> 8) as u8)) { mind::println!("{} VOLUME UP NOT READ: NO CHANNEL OF GPIO {} LENT", TAG, n); return None; }
        let read = |a: &mut Arbiter<Regs>, offset| a.read(args.slave, base + offset);
        let (Ok(kind), Ok(subtype), Ok(mode), Ok(pull), Ok(enable)) = (read(&mut arbiter, keys::GPIO_TYPE), read(&mut arbiter, keys::GPIO_SUBTYPE),
            read(&mut arbiter, keys::GPIO_MODE_CTL), read(&mut arbiter, keys::GPIO_DIG_PULL_CTL), read(&mut arbiter, keys::GPIO_EN_CTL)) else {
            mind::println!("{} VOLUME UP NOT READ: GPIO {}'S REGISTERS DID NOT ANSWER", TAG, n); return None;
        };
        mind::println!("{} VOLUME UP ON PMIC GPIO {}: TYPE {:#04x} SUBTYPE {:#04x} MODE {:#04x} PULL {:#04x} EN {:#04x}", TAG, n, kind, subtype, mode, pull, enable);
        if kind != keys::GPIO_TYPE_VALUE || !keys::gpio_reads(subtype, mode, enable) { mind::println!("{} VOLUME UP NOT READ: GPIO {} IS NO ENABLED INPUT (NOTHING HERE CONFIGURES IT)", TAG, n); return None; }
        Some(base + keys::GPIO_RT_STS)
    });
    let input = cap_info(SLOT_PRIV).0 == CAP_KIND_INPUT;
    let read = |arbiter: &mut Arbiter<Regs>, errors: &mut u32| -> Sample {
        let mut take = |r: Result<u8, Fault>| r.map_err(|e| { *errors += 1; if errors.is_power_of_two() { mind::println!("{} A READ FAILED: {:?} ({} SO FAR)", TAG, e, errors); } }).ok();
        let pon = take(arbiter.read(args.slave, args.pon + keys::PON_RT_STS));
        let line = up.and_then(|address| take(arbiter.read(args.slave, address)));
        Sample::from(pon, line)
    };
    let mut errors = 0u32;
    let first = read(&mut arbiter, &mut errors);
    mind::println!("{} POLLED EVERY {} MS; NOW POWER {}, VOLUME DOWN {}, VOLUME UP {}{}", TAG, POLL_MS, state(first.power), state(first.down), state(first.up),
        if input { "" } else { "; NO INPUT PRIVILEGE: KEYS ARE LOGGED, NONE GOES ON" });
    let mut keys = Keys::new();
    let mut said = [false; 3];
    loop {
        mind::time::sleep(POLL_MS);
        let now = mind::time::uptime_ms() as u64;
        let sample = read(&mut arbiter, &mut errors);
        keys.poll(sample, now, &mut |out| {
            let first = |key: Key, said: &mut [bool; 3]| !core::mem::replace(&mut said[key as usize], true);
            match out {
                Out::Volume(key, pressed) => {
                    let code = if key == Key::VolumeUp { KEY_VOLUME_UP } else { KEY_VOLUME_DOWN };
                    if pressed && first(key, &mut said) { mind::println!("{} {} PRESSED: KEY CODE {}{} (THE FIRST; THE NEXT NOT LOGGED)", TAG, name(key), code, if input { "" } else { " NOT SENT" }); }
                    if input { let word = input_event(0, code, 0, pressed, 0); let _ = input_key(word, word, false); }
                }
                Out::PowerDown => if first(Key::Power, &mut said) { mind::println!("{} POWER PRESSED (THE FIRST; THE NEXT NOT LOGGED)", TAG); },
                Out::Attention => if input { let _ = input_key(0, 0, true); },
                Out::PowerHeld => mind::println!("{} POWER HELD {} S: NOTHING IS SENT FOR IT", TAG, keys::LONG_MS / 1000),
            }
        });
    }
}
