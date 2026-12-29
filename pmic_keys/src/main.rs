#![no_std]
#![no_main]
// Ring 3 driver of a phone's keys on its PMIC (100005-DRV-0144): the POCO C40's PM6125, read through spmi_pmic, the
// service that owns its SPMI arbiter (100005-MOB-0030), and polled every POLL_MS, no interrupt bound. Volume up and
// down go to the focused task as their key codes (ABI 44), pressed, repeated while held and released. Only a hold takes focus back.
// A tap selects in the menu. SLOT_DEV0: spmi_pmic's client, badged for the
// PON block and GPIO 5, read only (100005-KRN-0361): the service refuses anything else, so no PMIC register can change.
// SLOT_PRIV: the input privilege; without it the keys are only logged. SLOT_DEV1, when init lends it with `backlight=`:
// the DSI host's page, of which only the generic packet FIFO is written: a short Power press then turns the screen's
// backlight off and on again (DCS 0x51, backlight.rs) outside the menu.
// Arguments: the arbiter's compatible string, then `slave=` (the PMIC's, 0), `pon=` (the PON block, 0x800) and
// `vol-up=` (the PMIC GPIO of volume up, 5); each has the POCO C40's value when absent.
use mind::abi::{input_event, BootInfo, CAP_KIND_ENDPOINT, CAP_KIND_INPUT, CAP_KIND_MMIO, KEY_MENU, KEY_VOLUME_DOWN, KEY_VOLUME_UP, SLOT_DEV0, SLOT_DEV1, SLOT_PRIV};
use mind::dev::{cap_info, input_key, Mmio};
use mind::idl::pmic;
use mind::ipc::Endpoint;

mod args;
mod backlight;
mod report;
mod keys;
// With DSI, mirror only the phone's key sequence to defer backlight toggles while the menu is active.
#[allow(dead_code)]
#[path = "../../shell/src/keymenu.rs"]
mod keymenu;
use keymenu::{Menu, Press};

use mind::abi;
mod shortcut;

struct Dsi(Mmio);
impl backlight::Bus for Dsi {
    fn read(&mut self, offset: usize) -> u32 { self.0.read32(offset) }
    fn write(&mut self, offset: usize, value: u32) { self.0.write32(offset, value) }
}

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
    mind::about!("pmic_keys — driver of a phone's keys on its PMIC (the POCO C40's PM6125, through spmi_pmic): volume up and down to the focused program, short Power outside the menu only toggles a lent backlight, hold Power for 2 s to open the menu, tap to select.\nUsage: started by init with the arbiter's compatible string and slave=, pon=, vol-up=.");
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
    // The screen's backlight, when init lent the DSI host and named the level to light it at.
    let mut screen = match args.backlight {
        Some(level) if cap_info(SLOT_DEV1).0 == CAP_KIND_MMIO => match Mmio::map(SLOT_DEV1) {
            Ok(map) if map.len() >= backlight::SPAN => {
                let dsi = Dsi(map);
                mind::println!("{} A SHORT POWER PRESS TURNS THE SCREEN OFF AND ON (DSI DCS 0x51, LEVEL {} OF {}); THE DSI HOST'S COMMAND CONFIG {:#010x}, STATUS {:#010x}",
                    TAG, level, backlight::MAX, dsi.0.read32(backlight::CMD_MODE_CFG), dsi.0.read32(backlight::CMD_PKT_STATUS));
                Some((dsi, level, true))
            }
            _ => { mind::println!("{} THE DSI HOST'S PAGE NOT MAPPED: POWER TAP ONLY SELECTS IN THE MENU", TAG); None }
        },
        _ => None,
    };
    let mut keys = Keys::new();
    let mut menu: Option<Menu> = None;
    let mut said = [false; 3];
    let probe = option_env!("MIND_POCO_SCAN_BENCH") == Some("sd-power8");
    let mut next_observation = 0;
    let reportable = screen.is_some() && cap_info(abi::SLOT_DISPLAY).0 == CAP_KIND_ENDPOINT;
    let mut panel = report::Panel::default();
    loop {
        mind::time::sleep(POLL_MS);
        let now = mind::time::uptime_ms() as u64;
        if let Some((bus, _, _)) = screen.as_mut().filter(|_| probe) {
            if let Some([power, mode, video, fifo, phy]) = backlight::observe(bus, now, &mut next_observation) {
                mind::println!("{} DSI POWER {:#x} MODE {:#x} VIDEO {:#x} FIFO {:#x} PHY {:#x}", TAG, power, mode, video, fifo, phy);
            }
        }
        if menu.is_some_and(|m| m.expired(now)) { menu = None; }
        let now_read = sample(&mut errors);
        keys.poll(now_read, now, menu.is_some_and(|m| m.confirm), &mut |out| {
            let first = |key: Key, said: &mut [bool; 3]| !core::mem::replace(&mut said[key as usize], true);
            match out {
                Out::Volume(key, pressed) => {
                    if pressed && menu.is_some() {
                        Menu::press_on(&mut menu, if key == Key::VolumeUp { Press::Up } else { Press::Down }, now, true);
                    }
                    let code = if key == Key::VolumeUp { KEY_VOLUME_UP } else { KEY_VOLUME_DOWN };
                    if pressed && first(key, &mut said) { mind::println!("{} {} PRESSED: KEY CODE {}{} (THE FIRST; THE NEXT NOT LOGGED)", TAG, name(key), code, if input { "" } else { " NOT SENT" }); }
                    if input { let word = input_event(0, code, 0, pressed, 0); let _ = input_key(word, word, false); }
                }
                Out::PowerDown => if first(Key::Power, &mut said) { mind::println!("{} POWER PRESSED (THE FIRST; THE NEXT NOT LOGGED)", TAG); },
                Out::PowerTap if menu.is_some() => {
                    Menu::press_on(&mut menu, Press::Tap, now, true);
                    if input { shortcut::send(out, input_key); }
                }
                Out::PowerTap => match screen.as_mut() {
                    Some((dsi, level, lit)) => {
                        let want = if *lit { 0 } else { *level };
                        match backlight::set(dsi, want) {
                            Ok(()) => { *lit = !*lit; panel.changed(*lit); mind::println!("{} THE SCREEN {}", TAG, if *lit { "ON" } else { "OFF" }); }
                            Err(e) => mind::println!("{} THE BACKLIGHT NOT SET: {:?}", TAG, e),
                        }
                    }
                    // A tap belongs only to an open menu. Never take the screen from a foreground application.
                    None => if input { shortcut::send(out, input_key); }
                },
                // Power held: the device's menu key, one press and one release (100005-KRN-0382), well before the PMIC's
                // stage reset and the bootloader's Power + Volume Down at about 10 s.
                Out::PowerHeld => {
                    mind::println!("{} POWER HELD {} S: KEY CODE {} (MENU){}", TAG, keys::LONG_MS / 1000, KEY_MENU, if input { "" } else { " NOT SENT" });
                    if let Err(e) = backlight::for_menu(&mut screen) {
                        mind::println!("{} CANNOT LIGHT THE SCREEN: {:?}, MENU KEY WITHHELD", TAG, e);
                        return;
                    }
                    if screen.is_some() { panel.changed(true); mind::println!("{} MENU BRIGHTNESS SENT", TAG); }
                    if input && shortcut::send(out, input_key) && screen.is_some() {
                        Menu::press_on(&mut menu, Press::Hold, now, true);
                    }
                }
            }
        });
        if reportable {
            panel.update(now, |lit| matches!(mind::idl::wire::with_timeout(20, ||
                mind::idl::display::backlight(Endpoint(abi::SLOT_DISPLAY), lit)), Ok(Ok(()))));
        }
    }
}
