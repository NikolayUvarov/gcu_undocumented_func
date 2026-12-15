#![no_std]
#![no_main]
// Ring 3 driver of a phone's keys on its PMIC (100005-DRV-0144): the POCO C40's PM6125, read through spmi_pmic, the
// service that owns its SPMI arbiter (100005-MOB-0030), and polled every POLL_MS, no interrupt bound. Volume up and
// down go to the focused task as their key codes (ABI 44), pressed, repeated while held and released; power, pressed
// briefly, is the attention key, which gives the focus back to its owner. SLOT_DEV0: spmi_pmic's client, badged for the
// PON block and GPIO 5, read only (100005-KRN-0361): the service refuses anything else, so no PMIC register can change.
// SLOT_PRIV: the input privilege; without it the keys are only logged.
// Arguments: the arbiter's compatible string, then `slave=` (the PMIC's, 0), `pon=` (the PON block, 0x800) and
// `vol-up=` (the PMIC GPIO of volume up, 5); each has the POCO C40's value when absent.
use mind::abi::{input_event, BootInfo, CAP_KIND_ENDPOINT, CAP_KIND_INPUT, KEY_MENU, KEY_VOLUME_DOWN, KEY_VOLUME_UP, SLOT_DEV0, SLOT_PRIV};
use mind::dev::{cap_info, input_key};
use mind::idl::pmic;
use mind::ipc::Endpoint;

mod args;
mod keys;

use args::args;
use keys::{Key, Keys, Out, Sample};

const TAG: &str = "[PMIC_KEYS]";
const POLL_MS: usize = 20;

/// Why a register was not read: the call failed, or the service answered an error.
#[derive(Debug)]
#[allow(dead_code)] // read by Debug, for the log
enum Fault { Call, Pmic(pmic::Error) }

// Register `address` of `slave` through the service.
fn read(slave: u8, address: u16) -> Result<u8, Fault> {
    match pmic::read(Endpoint(SLOT_DEV0), slave, address) { Ok(Ok(v)) => Ok(v), Ok(Err(e)) => Err(Fault::Pmic(e)), Err(_) => Err(Fault::Call) }
}

fn name(key: Key) -> &'static str { match key { Key::Power => "POWER", Key::VolumeDown => "VOLUME DOWN", Key::VolumeUp => "VOLUME UP" } }

// A key's state as read, for the log.
fn state(level: Option<bool>) -> &'static str { match level { Some(true) => "PRESSED", Some(false) => "UP", None => "NOT READ" } }

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("pmic_keys — driver of a phone's keys on its PMIC (the POCO C40's PM6125, through spmi_pmic): volume up and down to the focused program, power as the attention key.\nUsage: started by init with the arbiter's compatible string and slave=, pon=, vol-up=.");
    let args = args(mind::process::args_str());
    if args.compatible != args::COMPATIBLE {
        mind::println!("{} {} IS NO SPMI ARBITER THIS DRIVER SERVES: NOT DRIVEN", TAG, if args.compatible.is_empty() { "NO COMPATIBLE STRING" } else { args.compatible });
        return;
    }
    if cap_info(SLOT_DEV0).0 != CAP_KIND_ENDPOINT { mind::println!("{} NO CLIENT OF THE PMIC SERVICE IN SLOT_DEV0", TAG); return; }
    let ranges = pmic::ranges(Endpoint(SLOT_DEV0)).map(|l| l.len()).unwrap_or(0);
    mind::println!("{} THE PMIC SERVICE'S CLIENT: {} RANGES ALLOWED; PMIC SLAVE {}, PON {:#06x}", TAG, ranges, args.slave, args.pon);
    match read(args.slave, args.pon + keys::PON_TYPE) {
        Ok(keys::PON_TYPE_VALUE) => {}
        Ok(other) => { mind::println!("{} THE BLOCK AT {:#06x} IS OF TYPE {:#04x}, NOT PON'S: NOT DRIVEN", TAG, args.pon, other); return }
        Err(e) => { mind::println!("{} THE PON BLOCK NOT READ: {:?}: NOT DRIVEN", TAG, e); return }
    }
    // Volume up: a PMIC GPIO read only when it is an enabled input (this driver configures nothing).
    let up = args.vol_up.and_then(|n| {
        let base = keys::gpio(n);
        let at = |offset| read(args.slave, base + offset);
        let (kind, subtype, mode, pull, enable) = match (at(keys::GPIO_TYPE), at(keys::GPIO_SUBTYPE), at(keys::GPIO_MODE_CTL), at(keys::GPIO_DIG_PULL_CTL), at(keys::GPIO_EN_CTL)) {
            (Ok(a), Ok(b), Ok(c), Ok(d), Ok(e)) => (a, b, c, d, e),
            (first, ..) => { mind::println!("{} VOLUME UP NOT READ: GPIO {}'S REGISTERS DID NOT ANSWER ({:?})", TAG, n, first.err()); return None; }
        };
        mind::println!("{} VOLUME UP ON PMIC GPIO {}: TYPE {:#04x} SUBTYPE {:#04x} MODE {:#04x} PULL {:#04x} EN {:#04x}", TAG, n, kind, subtype, mode, pull, enable);
        if kind != keys::GPIO_TYPE_VALUE || !keys::gpio_reads(subtype, mode, enable) { mind::println!("{} VOLUME UP NOT READ: GPIO {} IS NO ENABLED INPUT (NOTHING HERE CONFIGURES IT)", TAG, n); return None; }
        Some(base + keys::GPIO_RT_STS)
    });
    let input = cap_info(SLOT_PRIV).0 == CAP_KIND_INPUT;
    let sample = |errors: &mut u32| -> Sample {
        let mut take = |r: Result<u8, Fault>| r.map_err(|e| { *errors += 1; if errors.is_power_of_two() { mind::println!("{} A READ FAILED: {:?} ({} SO FAR)", TAG, e, errors); } }).ok();
        let pon = take(read(args.slave, args.pon + keys::PON_RT_STS));
        let line = up.and_then(|address| take(read(args.slave, address)));
        Sample::from(pon, line)
    };
    let mut errors = 0u32;
    let first = sample(&mut errors);
    mind::println!("{} POLLED EVERY {} MS; NOW POWER {}, VOLUME DOWN {}, VOLUME UP {}{}", TAG, POLL_MS, state(first.power), state(first.down), state(first.up),
        if input { "" } else { "; NO INPUT PRIVILEGE: KEYS ARE LOGGED, NONE GOES ON" });
    let mut keys = Keys::new();
    let mut said = [false; 3];
    loop {
        mind::time::sleep(POLL_MS);
        let now = mind::time::uptime_ms() as u64;
        let now_read = sample(&mut errors);
        keys.poll(now_read, now, &mut |out| {
            let first = |key: Key, said: &mut [bool; 3]| !core::mem::replace(&mut said[key as usize], true);
            match out {
                Out::Volume(key, pressed) => {
                    let code = if key == Key::VolumeUp { KEY_VOLUME_UP } else { KEY_VOLUME_DOWN };
                    if pressed && first(key, &mut said) { mind::println!("{} {} PRESSED: KEY CODE {}{} (THE FIRST; THE NEXT NOT LOGGED)", TAG, name(key), code, if input { "" } else { " NOT SENT" }); }
                    if input { let word = input_event(0, code, 0, pressed, 0); let _ = input_key(word, word, false); }
                }
                Out::PowerDown => if first(Key::Power, &mut said) { mind::println!("{} POWER PRESSED (THE FIRST; THE NEXT NOT LOGGED)", TAG); },
                Out::Attention => if input { let _ = input_key(0, 0, true); },
                // Power held: the device's menu key, one press and one release (100005-KRN-0382), well before the PMIC's
                // stage reset and the bootloader's Power + Volume Down at about 10 s.
                Out::PowerHeld => {
                    mind::println!("{} POWER HELD {} S: KEY CODE {} (MENU){}", TAG, keys::LONG_MS / 1000, KEY_MENU, if input { "" } else { " NOT SENT" });
                    if input { for pressed in [true, false] { let word = input_event(0, KEY_MENU, 0, pressed, 0); let _ = input_key(word, word, false); } }
                }
            }
        });
    }
}
