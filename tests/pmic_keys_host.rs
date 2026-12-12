//! pmic_keys (100005-DRV-0144) against a model of Qualcomm's SPMI arbiter version 5 and a PMIC behind it: the core's
//! version, features and channel map (some words empty, a peripheral mapped twice), observer channels that run a read
//! command against the PMIC's register file and say done, failed or nothing; the PON block's real-time status and a
//! PMIC GPIO as the POCO C40's PM6125 has them (Xiaomi's frost tree). Then the keys: their decoding, a glitch, a press,
//! a held volume key's repeats, power's short and long press, a key not read, init's arguments and the event words.
//! The model is written from Linux's spmi-pmic-arb.c and U-Boot's spmi-msm.c, not from the phone (MC-12.1).
#![allow(dead_code)]
#[path = "../common/abi.rs"]
mod abi;
#[path = "../pmic_keys/src/args.rs"]
mod args;
#[path = "../pmic_keys/src/keys.rs"]
mod keys;
#[path = "../libmind/src/keys.rs"]
mod mind_keys;
#[path = "../pmic_keys/src/spmi.rs"]
mod spmi;

use keys::{Key, Keys, Out, Sample};
use spmi::{Arbiter, Bus, Fault, Region};
use std::collections::HashMap;

// The arbiter's registers as Linux's spmi-pmic-arb.c gives them, apart from the driver's constants so that a wrong one shows.
mod hw {
    pub const VERSION: usize = 0x0;
    pub const FEATURES: usize = 0x4;
    pub const MAP_V5: usize = 0x900;
    pub const OBS_STRIDE: usize = 0x80;
    pub const CMD: usize = 0x0;
    pub const CONFIG: usize = 0x4;
    pub const STATUS: usize = 0x8;
    pub const RDATA0: usize = 0x18;
}

/// What a channel answers.
#[derive(Clone, Copy, PartialEq)]
enum Answer { Done, Status(u32), Never }

struct Model {
    version: u32,
    features: u32,
    map: Vec<u32>,
    // (slave, address) -> value.
    pmic: HashMap<(u8, u16), u8>,
    observer: HashMap<usize, u32>,
    commands: Vec<(usize, u32)>,
    config_before_cmd: bool,
    answer: HashMap<usize, Answer>,
}

impl Model {
    fn phone() -> Self {
        let mut map = vec![0u32; 512];
        // Channel n: slave << 16 | peripheral << 8 (version 5's word); bit 24 (the interrupt owner) on some.
        let ppid = |slave: u32, peripheral: u32| slave << 16 | peripheral << 8;
        map[3] = ppid(0, 0x05);
        map[7] = ppid(0, 0x08) | 1 << 24; // PON
        map[9] = ppid(1, 0x08); // slave 1's peripheral of the same number
        map[40] = ppid(0, 0xC4); // GPIO 5
        map[41] = ppid(0, 0xC4); // mapped again for another execution environment
        map[100] = ppid(1, 0x55);
        let mut pmic = HashMap::new();
        pmic.insert((0, 0x0804), 0x01); // PON's type
        pmic.insert((0, 0x0810), 0x00);
        pmic.insert((0, 0xC404), 0x10);
        pmic.insert((0, 0xC405), 0x10); // LV
        pmic.insert((0, 0xC440), 0x00); // digital input
        pmic.insert((0, 0xC442), 0x00); // 30 µA up
        pmic.insert((0, 0xC446), 0x80);
        pmic.insert((0, 0xC410), 0x01); // the line high: not pressed
        pmic.insert((1, 0x0810), 0xFF);
        Model { version: 0x5000_0000, features: 0x1FF, map, pmic, observer: HashMap::new(), commands: vec![], config_before_cmd: true, answer: HashMap::new() }
    }
    fn set(&mut self, slave: u8, address: u16, value: u8) { self.pmic.insert((slave, address), value); }
}

struct Shared(std::rc::Rc<std::cell::RefCell<Model>>);

impl Bus for Shared {
    fn read(&mut self, region: Region, offset: usize) -> u32 {
        let m = self.0.borrow();
        match region {
            Region::Core => match offset {
                hw::VERSION => m.version,
                hw::FEATURES => m.features,
                o if (hw::MAP_V5..hw::MAP_V5 + 4 * 512).contains(&o) => { assert_eq!(o % 4, 0); m.map[(o - hw::MAP_V5) / 4] }
                o => panic!("the core read at {:#x}", o),
            },
            Region::Observer => *m.observer.get(&offset).unwrap_or(&0),
        }
    }
    fn write(&mut self, region: Region, offset: usize, value: u32) {
        assert_eq!(region, Region::Observer, "the driver writes nothing in the core");
        let mut m = self.0.borrow_mut();
        let (channel, register) = (offset / hw::OBS_STRIDE, offset % hw::OBS_STRIDE);
        match register {
            hw::CONFIG => { assert_eq!(value, 0, "interrupt mode stays off"); m.observer.insert(offset, value); }
            hw::CMD => {
                if m.observer.get(&(channel * hw::OBS_STRIDE + hw::CONFIG)) != Some(&0) { m.config_before_cmd = false; }
                m.commands.push((channel, value));
                let (opcode, register, count) = (value >> 27, (value >> 4) & 0xFF, value & 0x7);
                assert_eq!(opcode, 1, "only EXT_READL is sent");
                let ppid = m.map[channel] >> 8 & 0xFFF;
                let (slave, peripheral) = ((ppid >> 8) as u8, (ppid & 0xFF) as u16);
                let address = peripheral << 8 | register as u16;
                let mut data = 0u32;
                for k in 0..=count { data |= (*m.pmic.get(&(slave, address + k as u16)).unwrap_or(&0) as u32) << (8 * k); }
                let base = channel * hw::OBS_STRIDE;
                match *m.answer.get(&channel).unwrap_or(&Answer::Done) {
                    Answer::Done => { m.observer.insert(base + hw::RDATA0, data); m.observer.insert(base + hw::STATUS, 1); }
                    Answer::Status(s) => { m.observer.insert(base + hw::STATUS, s); }
                    Answer::Never => { m.observer.insert(base + hw::STATUS, 0); }
                }
            }
            other => panic!("an observer channel written at {:#x}", other),
        }
    }
}

fn arbiter(model: Model) -> (Arbiter<Shared>, std::rc::Rc<std::cell::RefCell<Model>>) {
    let shared = std::rc::Rc::new(std::cell::RefCell::new(model));
    (Arbiter::new(Shared(shared.clone())).unwrap_or_else(|e| panic!("{:?}", e)), shared)
}

#[test]
fn the_constants_are_the_arbiters() {
    assert_eq!((spmi::VERSION, spmi::FEATURES, spmi::APID_MAP), (hw::VERSION, hw::FEATURES, hw::MAP_V5));
    assert_eq!((spmi::CMD, spmi::CONFIG, spmi::STATUS, spmi::RDATA0, spmi::CHANNEL_STRIDE), (hw::CMD, hw::CONFIG, hw::STATUS, hw::RDATA0, hw::OBS_STRIDE));
    // The core node's range on the phone is 0x1100 bytes: the map's last word ends there.
    assert_eq!(spmi::CORE_SPAN, 0x1100);
    // Linux: cmd = (opc << 27) | ((addr & 0xff) << 4) | (bc & 0x7); EXT_READL is 1; U-Boot's count, 1.
    assert_eq!(spmi::command(0x10), 1 << 27 | 0x10 << 4 | 1);
}

#[test]
fn only_version_5_is_driven() {
    for version in [0x2001_0000, 0x3000_0000, 0x7000_0000, 0, 0xFFFF_FFFF] {
        let mut model = Model::phone();
        model.version = version;
        let shared = std::rc::Rc::new(std::cell::RefCell::new(model));
        assert_eq!(Arbiter::new(Shared(shared)).err(), Some(Fault::Version(version)));
    }
    let mut model = Model::phone();
    model.version = 0x5002_0000;
    assert!(Arbiter::new(Shared(std::rc::Rc::new(std::cell::RefCell::new(model)))).is_ok());
}

#[test]
fn the_map_names_each_peripherals_first_channel() {
    let (a, _) = arbiter(Model::phone());
    assert_eq!(a.channels, 0x1FF);
    assert_eq!(a.mapped, 6);
    assert_eq!(a.channel(0, 0x08), Some(7));
    assert_eq!(a.channel(1, 0x08), Some(9));
    assert_eq!(a.channel(0, 0xC4), Some(40));
    // An empty word is no channel of slave 0's peripheral 0.
    assert_eq!(a.channel(0, 0x00), None);
    assert_eq!(a.channel(2, 0x08), None);
    // Channels past FEATURES' count are not read.
    let mut model = Model::phone();
    model.features = 41;
    model.map[300] = 0x0A_00 << 8;
    let (a, _) = arbiter(model);
    assert_eq!((a.channels, a.channel(0, 0xC4)), (41, Some(40)));
}

#[test]
fn a_register_is_read_through_its_observer_channel() {
    let (mut a, model) = arbiter(Model::phone());
    model.borrow_mut().set(0, 0x0810, 0x02);
    assert_eq!(a.read(0, 0x0810), Ok(0x02));
    assert_eq!(a.read(0, 0x0804), Ok(0x01));
    assert_eq!(a.read(1, 0x0810), Ok(0xFF));
    let m = model.borrow();
    assert!(m.config_before_cmd);
    assert_eq!(m.commands, vec![(7, 1 << 27 | 0x10 << 4 | 1), (7, 1 << 27 | 0x04 << 4 | 1), (9, 1 << 27 | 0x10 << 4 | 1)]);
}

#[test]
fn a_failed_read_says_why() {
    let (mut a, model) = arbiter(Model::phone());
    assert_eq!(a.read(0, 0x4400), Err(Fault::NoChannel(0, 0x44)));
    model.borrow_mut().answer.insert(7, Answer::Status(1 << 2)); // denied
    assert_eq!(a.read(0, 0x0810), Err(Fault::Status(4)));
    model.borrow_mut().answer.insert(7, Answer::Never);
    assert_eq!(a.read(0, 0x0810), Err(Fault::Timeout));
    model.borrow_mut().answer.remove(&7);
    assert_eq!(a.read(0, 0x0810), Ok(0));
}

#[test]
fn the_pmics_blocks_are_where_the_frost_tree_puts_them() {
    assert_eq!(keys::gpio(1), 0xC000);
    assert_eq!(keys::gpio(5), 0xC400);
    assert_eq!((keys::PON_RT_STS, keys::PON_POWER, keys::PON_RESIN), (0x10, 1, 2));
    assert_eq!((keys::GPIO_RT_STS, keys::GPIO_MODE_CTL, keys::GPIO_DIG_PULL_CTL, keys::GPIO_EN_CTL), (0x10, 0x40, 0x42, 0x46));
    // LV/MV GPIOs keep the direction in bits 1:0, the older ones in 6:4; the block must be enabled.
    assert!(keys::gpio_reads(0x10, 0x00, 0x80));
    assert!(keys::gpio_reads(0x11, 0x02, 0x80));
    assert!(!keys::gpio_reads(0x10, 0x01, 0x80)); // an output
    assert!(!keys::gpio_reads(0x10, 0x00, 0x00)); // disabled
    assert!(keys::gpio_reads(0x09, 0x00, 0x80));
    assert!(!keys::gpio_reads(0x09, 0x10, 0x80));
    assert!(keys::gpio_reads(0x09, 0x20, 0x80));
}

#[test]
fn a_sample_reads_the_pon_status_and_the_line() {
    assert_eq!(Sample::from(Some(0), Some(1)), Sample { power: Some(false), down: Some(false), up: Some(false) });
    assert_eq!(Sample::from(Some(1), Some(0)), Sample { power: Some(true), down: Some(false), up: Some(true) });
    assert_eq!(Sample::from(Some(2), None), Sample { power: Some(false), down: Some(true), up: None });
    assert_eq!(Sample::from(None, Some(1)), Sample { power: None, down: None, up: Some(false) });
    // Other bits of RT_STS are not the keys'.
    assert_eq!(Sample::from(Some(0xFC), Some(0xFE)), Sample { power: Some(false), down: Some(false), up: Some(true) });
}

fn run(keys: &mut Keys, polls: &[(Sample, u64)]) -> Vec<(u64, Out)> {
    let mut outs = vec![];
    for &(sample, now) in polls { keys.poll(sample, now, &mut |o| outs.push((now, o))); }
    outs
}

fn idle() -> Sample { Sample::from(Some(0), Some(1)) }
fn up_pressed() -> Sample { Sample::from(Some(0), Some(0)) }

#[test]
fn a_glitch_of_one_poll_is_no_press() {
    let mut keys = Keys::new();
    let outs = run(&mut keys, &[(idle(), 0), (up_pressed(), 20), (idle(), 40), (idle(), 60), (Sample::from(Some(2), Some(1)), 80), (idle(), 100)]);
    assert!(outs.is_empty(), "{:?}", outs);
    assert!(!keys.held(Key::VolumeUp));
}

#[test]
fn a_held_volume_key_repeats_and_is_released() {
    let mut keys = Keys::new();
    let mut polls = vec![(idle(), 0)];
    for t in (20..=1000).step_by(20) { polls.push((up_pressed(), t)); }
    polls.push((idle(), 1020));
    polls.push((idle(), 1040));
    let outs = run(&mut keys, &polls);
    // Pressed at the second poll (40 ms), again 500 ms later, then every 150 ms, released at the second idle poll.
    let at: Vec<u64> = outs.iter().map(|(t, _)| *t).collect();
    assert_eq!(at, vec![40, 540, 700, 860, 1040]);
    assert!(outs[..4].iter().all(|(_, o)| *o == Out::Volume(Key::VolumeUp, true)));
    assert_eq!(outs[4].1, Out::Volume(Key::VolumeUp, false));
}

#[test]
fn volume_down_is_pons_resin() {
    let mut keys = Keys::new();
    let down = Sample::from(Some(keys::PON_RESIN), Some(1));
    let outs = run(&mut keys, &[(down, 0), (down, 20), (idle(), 40), (idle(), 60)]);
    assert_eq!(outs, vec![(20, Out::Volume(Key::VolumeDown, true)), (60, Out::Volume(Key::VolumeDown, false))]);
}

#[test]
fn power_briefly_is_attention_and_long_is_only_said() {
    let power = Sample::from(Some(keys::PON_POWER), Some(1));
    let mut keys = Keys::new();
    let outs = run(&mut keys, &[(power, 0), (power, 20), (power, 300), (idle(), 320), (idle(), 340)]);
    assert_eq!(outs, vec![(20, Out::PowerDown), (340, Out::Attention)]);
    let mut keys = Keys::new();
    let mut polls = vec![(power, 0)];
    for t in (20..=3000).step_by(20) { polls.push((power, t)); }
    polls.extend([(idle(), 3020), (idle(), 3040)]);
    let outs = run(&mut keys, &polls);
    assert_eq!(outs, vec![(20, Out::PowerDown), (2020, Out::PowerHeld)]);
}

#[test]
fn a_key_not_read_keeps_its_state() {
    let mut keys = Keys::new();
    let none = Sample { power: Some(false), down: Some(false), up: None };
    let outs = run(&mut keys, &[(up_pressed(), 0), (up_pressed(), 20), (none, 40), (none, 60), (up_pressed(), 80)]);
    // Held through the polls that could not read it, no release, no second press; a repeat once it is read again past the delay.
    assert_eq!(outs, vec![(20, Out::Volume(Key::VolumeUp, true))]);
    let outs = run(&mut keys, &[(up_pressed(), 600)]);
    assert_eq!(outs, vec![(600, Out::Volume(Key::VolumeUp, true))]);
}

#[test]
fn inits_arguments() {
    let a = args::args("qcom,spmi-pmic-arb");
    assert_eq!(a, args::Args { compatible: args::COMPATIBLE, slave: 0, pon: 0x800, vol_up: Some(5) });
    let a = args::args("qcom,spmi-pmic-arb slave=1 pon=0x1300 vol-up=3");
    assert_eq!((a.slave, a.pon, a.vol_up), (1, 0x1300, Some(3)));
    let a = args::args("qcom,spmi-pmic-arb vol-up=none slave=16 pon=0x801");
    assert_eq!((a.slave, a.pon, a.vol_up), (0, 0x800, None));
    assert_eq!(args::args("").compatible, "");
}

#[test]
fn the_event_words_are_the_volume_keys() {
    use abi::*;
    for (code, named) in [(KEY_VOLUME_UP, mind_keys::Code::VolumeUp), (KEY_VOLUME_DOWN, mind_keys::Code::VolumeDown)] {
        let press = input_event(0, code, 0, true, 0);
        assert_eq!(mind_keys::Key::from_event(press).map(mind_keys::Key::code), Some(named));
        let release = input_event(0, code, 0, false, 0);
        assert_eq!(mind_keys::Key::from_event(release), None);
        assert_eq!((event_key(release), event_byte(press)), (code, 0));
    }
}
