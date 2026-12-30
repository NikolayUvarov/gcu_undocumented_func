//! spmi_pmic (100005-MOB-0030) against a model of Qualcomm's SPMI arbiter version 5 and a PMIC behind it: the core's
//! version, features and channel map (some words empty, a peripheral mapped twice), observer channels that run a read
//! and read-write channels that run a write against the PMIC's register file and say done, failed or nothing. Then the
//! badges init gives the clients (100005-KRN-0361): each reaches only its registers, and a refused request touches
//! no register. The model is written from Linux's spmi-pmic-arb.c and U-Boot's spmi-msm.c, not from the phone (MC-12.1).
#![allow(dead_code)]
#[path = "../common/jr510_pmic.rs"]
mod jr510_pmic;
#[path = "../init/src/power.rs"]
mod power;
#[path = "../spmi_pmic/src/off.rs"]
mod off;
#[path = "../spmi_pmic/src/serve.rs"]
mod serve;
#[path = "../spmi_pmic/src/spmi.rs"]
mod spmi;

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
    pub const RW_STRIDE: usize = 0x10000;
    pub const WDATA0: usize = 0x10;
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
    // Read-write channels' registers, the writes done (slave, address, value), and the bytes lent of each range.
    channels: HashMap<usize, u32>,
    writes: Vec<(u8, u16, u8)>,
    lent: [usize; 3],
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
        Model { version: 0x5000_0000, features: 0x1FF, map, pmic, observer: HashMap::new(), commands: vec![], config_before_cmd: true, answer: HashMap::new(), channels: HashMap::new(), writes: vec![], lent: [0x1100, 0x200_0000, 0x10000] }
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
            Region::Observer => { assert!(offset + 4 <= m.lent[2]); *m.observer.get(&offset).unwrap_or(&0) }
            Region::Channels => { assert!(offset + 4 <= m.lent[1]); *m.channels.get(&offset).unwrap_or(&0) }
        }
    }
    fn write(&mut self, region: Region, offset: usize, value: u32) {
        assert_ne!(region, Region::Core, "the service writes nothing in the core");
        let mut m = self.0.borrow_mut();
        if region == Region::Channels {
            assert!(offset + 4 <= m.lent[1]);
            let (channel, register) = (offset / hw::RW_STRIDE, offset % hw::RW_STRIDE);
            match register {
                hw::WDATA0 => { m.channels.insert(offset, value); }
                hw::CMD => {
                    let (opcode, register, count) = (value >> 27, (value >> 4) & 0xFF, value & 0x7);
                    assert_eq!((opcode, count), (0, 0), "only EXT_WRITEL of one byte is sent");
                    let ppid = m.map[channel] >> 8 & 0xFFF;
                    let (slave, address) = ((ppid >> 8) as u8, ((ppid & 0xFF) << 8 | register) as u16);
                    let data = *m.channels.get(&(channel * hw::RW_STRIDE + hw::WDATA0)).expect("WDATA0 before CMD") as u8;
                    let base = channel * hw::RW_STRIDE;
                    match *m.answer.get(&channel).unwrap_or(&Answer::Done) {
                        Answer::Done => { m.pmic.insert((slave, address), data); m.writes.push((slave, address, data)); m.channels.insert(base + hw::STATUS, 1); }
                        Answer::Status(s) => { m.channels.insert(base + hw::STATUS, s); }
                        Answer::Never => { m.channels.insert(base + hw::STATUS, 0); }
                    }
                }
                other => panic!("a read-write channel written at {:#x}", other),
            }
            return;
        }
        assert!(offset + 4 <= m.lent[2]);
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
    fn len(&self, region: Region) -> usize { self.0.borrow().lent[match region { Region::Core => 0, Region::Channels => 1, Region::Observer => 2 }] }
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
    // EXT_WRITEL is 0, one byte: count 0; version 5's read-write channel n at chnls + 0x10000 * n, WDATA0 at 0x10.
    assert_eq!(spmi::write_command(0x40), 0x40 << 4);
    assert_eq!((spmi::RW_STRIDE, spmi::WDATA0), (hw::RW_STRIDE, hw::WDATA0));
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
fn a_register_is_written_through_its_read_write_channel() {
    let mut model = Model::phone();
    model.map[60] = 0x61 << 8; // slave 0's peripheral 0x61, the RTC's alarm data
    let (mut a, model) = arbiter(model);
    assert_eq!(a.write(0, 0x6140, 3), Ok(()));
    assert_eq!(model.borrow().writes, vec![(0, 0x6140, 3)]);
    assert_eq!(a.read(0, 0x6140), Ok(3));
    model.borrow_mut().answer.insert(60, Answer::Status(1 << 2));
    assert_eq!(a.write(0, 0x6140, 3), Err(Fault::Status(4)));
    assert_eq!(a.write(1, 0x6140, 3), Err(Fault::NoChannel(1, 0x61)));
}

#[test]
fn nothing_past_the_ranges_lent_is_touched() {
    // A channel past the observer window or the read-write channels lent is no channel; a short core is refused.
    let mut model = Model::phone();
    model.lent = [0x1100, 0x10000 * 40, 0x80 * 40];
    let (mut a, _) = arbiter(model);
    assert_eq!(a.read(0, 0xC410), Err(Fault::NoChannel(0, 0xC4)));
    assert_eq!(a.read(0, 0x0810), Ok(0));
    let mut model = Model::phone();
    model.lent[0] = 0x1000;
    assert_eq!(Arbiter::new(Shared(std::rc::Rc::new(std::cell::RefCell::new(model)))).err(), Some(Fault::Core(0x1000)));
}

fn phone_with_reason() -> (Arbiter<Shared>, std::rc::Rc<std::cell::RefCell<Model>>) {
    let mut model = Model::phone();
    model.map[60] = 0x61 << 8;
    model.set(0, 0x6140, 0);
    arbiter(model)
}

#[test]
fn the_keys_badge_reads_pon_and_gpio_5_and_writes_nothing() {
    use jr510_pmic::*;
    let (mut a, model) = phone_with_reason();
    model.borrow_mut().set(0, 0x0810, 0x02);
    assert_eq!(serve::read(&mut a, BADGE_KEYS, 0, 0x0810), Ok(0x02));
    assert_eq!(serve::read(&mut a, BADGE_KEYS, 0, 0xC410), Ok(0x01));
    // Slave 1's block of the same number, the reboot reason, and a write to PON itself: refused.
    let commands = model.borrow().commands.len();
    assert_eq!(serve::read(&mut a, BADGE_KEYS, 1, 0x0810), Err(serve::Error::Denied));
    assert_eq!(serve::read(&mut a, BADGE_KEYS, 0, 0x6140), Err(serve::Error::Denied));
    assert_eq!(serve::read(&mut a, BADGE_KEYS, 0, 0x0900), Err(serve::Error::Denied));
    assert_eq!(serve::write(&mut a, BADGE_KEYS, 0, 0x0810, 0), Err(serve::Error::Denied));
    assert_eq!(serve::write(&mut a, BADGE_KEYS, 0, 0x6140, REBOOT_BOOTLOADER), Err(serve::Error::Denied));
    // A refused request reaches no register.
    assert_eq!(model.borrow().commands.len(), commands);
    assert!(model.borrow().writes.is_empty());
}

#[test]
fn the_reboot_reasons_badge_writes_only_bootloader_there() {
    use jr510_pmic::*;
    let (mut a, model) = phone_with_reason();
    assert_eq!(serve::write(&mut a, BADGE_REBOOT_REASON, 0, 0x6140, 0), Err(serve::Error::Denied));
    assert_eq!(serve::write(&mut a, BADGE_REBOOT_REASON, 0, 0x6141, 3), Err(serve::Error::Denied));
    assert_eq!(serve::write(&mut a, BADGE_REBOOT_REASON, 1, 0x6140, 3), Err(serve::Error::Denied));
    assert_eq!(serve::read(&mut a, BADGE_REBOOT_REASON, 0, 0x0810), Err(serve::Error::Denied));
    assert!(model.borrow().writes.is_empty());
    assert_eq!(serve::write(&mut a, BADGE_REBOOT_REASON, 0, 0x6140, 3), Ok(()));
    assert_eq!(serve::read(&mut a, BADGE_REBOOT_REASON, 0, 0x6140), Ok(3));
    assert_eq!(model.borrow().writes, vec![(0, 0x6140, 3)]);
}

#[test]
fn no_badge_or_an_unknown_one_may_do_nothing() {
    let (mut a, model) = phone_with_reason();
    for badge in [0u16, 3, 0x100, 0xFFFF] {
        assert!(jr510_pmic::grants(badge).is_empty());
        assert_eq!(serve::read(&mut a, badge, 0, 0x0810), Err(serve::Error::Denied));
        assert_eq!(serve::write(&mut a, badge, 0, 0x6140, 3), Err(serve::Error::Denied));
    }
    assert!(model.borrow().commands.is_empty() && model.borrow().writes.is_empty());
}

#[test]
fn the_arbiters_faults_are_pmic_wits_errors() {
    let (mut a, model) = phone_with_reason();
    model.borrow_mut().answer.insert(7, Answer::Never);
    assert_eq!(serve::read(&mut a, jr510_pmic::BADGE_KEYS, 0, 0x0810), Err(serve::Error::Timeout));
    model.borrow_mut().answer.insert(7, Answer::Status(2));
    assert_eq!(serve::read(&mut a, jr510_pmic::BADGE_KEYS, 0, 0x0810), Err(serve::Error::Failed));
    // The keys' GPIO with no channel mapped.
    let (mut a, _) = arbiter({ let mut m = Model::phone(); m.map[40] = 0; m.map[41] = 0; m });
    assert_eq!(serve::read(&mut a, jr510_pmic::BADGE_KEYS, 0, 0xC410), Err(serve::Error::NoChannel));
}

#[test]
fn only_the_current_shell_and_then_init_can_prepare_shutdown() {
    use jr510_pmic::*;
    assert!(off_allowed(42, 17, 17, 42));
    assert!(!off_allowed(42, 0, 0, 42));
    assert!(!off_allowed(42, 16, 17, 42));
    assert!(!off_allowed(0, 17, 17, 42));
    let (mut a, model) = phone_with_reason();
    for (badge, pid) in [(0, 1), (BADGE_KEYS, 1), (BADGE_REBOOT_REASON, 1), (BADGE_OFF, 2)] {
        assert_eq!(off::prepare(&mut off::Pmic(&mut a, |_| {}), badge, pid), Err(serve::Error::Denied));
    }
    assert_eq!(serve::write(&mut a, BADGE_OFF, 0, 0x85a, 4), Err(serve::Error::Denied));
    assert!(model.borrow().commands.is_empty() && model.borrow().writes.is_empty());
}

#[test]
fn frost_changes_only_the_two_selected_actions_and_preserves_wake_and_recovery() {
    let (mut a, model) = phone_with_reason();
    for (addr, value) in [(0x804,1), (0x805,4), (0x810,4), (0x842,8), (0x843,0x80), (0x84a,1),
                          (0x84b,0x80), (0x880,0xe4), (0x85a,0xb1), (0x85b,0x82)] {
        model.borrow_mut().set(0,addr,value);
    }
    let mut p = off::Pmic(&mut a, |_| {});
    for _ in 0..2 {
        assert_eq!(off::long_power(&mut p), Ok(off::KeyAction::Armed));
        off::prepare(&mut p, jr510_pmic::BADGE_OFF, 1).unwrap();
    }
    assert_eq!(model.borrow().writes, [(0,0x843,0), (0,0x842,4), (0,0x843,0x80),
                                      (0,0x85b,2), (0,0x85a,0xb4), (0,0x85b,0x82)]);
}

#[test]
fn refuse_unsafe_hardware_or_still_pressed_keys_without_any_write() {
    use serve::Error::*;
    for (addr, value, key, error) in [
        (0x880, 0x64, false, Failed), (0x805, 5, false, Failed), (0x85b, 0, false, Failed), (0x85a, 0xf, false, Failed),
        (0x810, 1, false, Timeout), (0x810, 2, false, Timeout), (0x880, 0x64, true, Failed),
        (0x84b, 0, true, Failed), (0x84a, 4, true, Failed), (0x843, 0, true, Failed),
    ] {
        let (mut a, model) = phone_with_reason();
        for (at, v) in [(0x804,1), (0x805,4), (0x810,4), (0x842,8), (0x843,0x80), (0x84a,1),
                        (0x84b,0x80), (0x880,0xa4), (0x85a,1), (0x85b,0x80), (addr,value)] {
            model.borrow_mut().set(0,at,v);
        }
        let mut p = off::Pmic(&mut a, |_| {});
        let r = if key { off::long_power(&mut p).map(|_| ()) }
                else { off::prepare(&mut p, jr510_pmic::BADGE_OFF, 1).map(|_| ()) };
        assert_eq!(r, Err(error));
        assert!(model.borrow().writes.is_empty());
    }
}

#[test]
fn wait_for_stable_release_and_restore_after_an_ambiguous_write() {
    use serve::Error;
    struct Port { ctrl: [u8; 2], samples: usize, writes: usize, fault: usize, corrupt: bool }
    impl off::Port for Port {
        fn wait(&mut self, ms: usize) { assert!(matches!(ms, 1 | 20)); }
        fn read(&mut self, addr: u16) -> Result<u8, Error> {
            Ok(match addr {
                0x804 => 1, 0x805 => 4, 0x880 => 0xa4,
                0x810 => { self.samples += 1; [1, 0, 1, 0, 0][self.samples - 1] }
                0x85a | 0x85b => {
                    let v = self.ctrl[(addr - 0x85a) as usize];
                    if self.corrupt && self.writes == self.fault { self.corrupt = false; v ^ 1 } else { v }
                }
                _ => panic!("unexpected register"),
            })
        }
        fn write(&mut self, addr: u16, v: u8) -> Result<(), Error> {
            assert_eq!(self.samples, 5);
            self.writes += 1;
            self.ctrl[(addr - 0x85a) as usize] = v;
            if !self.corrupt && self.writes == self.fault { Err(Error::Failed) } else { Ok(()) }
        }
    }
    for fault in 1..=3 {
        for corrupt in [true, false] {
            let mut p = Port { ctrl: [1, 0x80], samples: 0, writes: 0, fault, corrupt };
            assert_eq!(off::prepare(&mut p, jr510_pmic::BADGE_OFF, 1), Err(Error::Failed));
            assert_eq!(p.ctrl, [1, 0x80]);
        }
    }
}

#[test]
fn cable_wake_is_never_written_even_when_read_only_or_shutdown_fails() {
    use serve::Error;
    struct Wake { trigger: u8, writable: bool, valid: bool, writes: Vec<u8> }
    impl off::Port for Wake {
        fn read(&mut self, addr: u16) -> Result<u8, Error> {
            Ok(match addr {
                0x804 => 1, 0x805 => 4, 0x810 => 4,
                0x880 => self.trigger, 0x85a => 4, 0x85b if self.valid => 0x80,
                0x85b => return Err(Error::Timeout), _ => panic!("unexpected register"),
            })
        }
        fn write(&mut self, addr: u16, v: u8) -> Result<(), Error> {
            assert_eq!(addr, 0x880);
            self.writes.push(v);
            if self.writable { self.trigger = v; }
            Ok(())
        }
        fn wait(&mut self, ms: usize) { assert_eq!(ms, 20); }
    }
    for trigger in 0x80..=0xff {
        let mut p = Wake { trigger, writable: true, valid: true, writes: Vec::new() };
        off::prepare(&mut p, jr510_pmic::BADGE_OFF, 1).unwrap();
        assert_eq!(p.trigger, trigger);
        assert!(p.writes.is_empty());
        p.writable = false;
        off::prepare(&mut p, jr510_pmic::BADGE_OFF, 1).unwrap();
        assert!(p.writes.is_empty());
    }
    for writable in [true, false] {
        let mut p = Wake { trigger: 0xe4, writable, valid: false, writes: Vec::new() };
        let error = Error::Timeout;
        assert_eq!(off::prepare(&mut p, jr510_pmic::BADGE_OFF, 1), Err(error));
        assert_eq!(p.trigger, 0xe4);
        assert!(p.writes.is_empty());
    }
}

#[test]
fn holding_either_key_at_boot_defers_the_change_until_a_fresh_release() {
    use jr510_pmic::BADGE_KEYS;
    let (mut a, model) = phone_with_reason();
    for (addr, value) in [(0x804,1), (0x805,4), (0x842,8), (0x843,0x80), (0x84a,1),
                          (0x84b,0x80), (0x880,0xe4)] {
        model.borrow_mut().set(0,addr,value);
    }
    let mut p = off::Pmic(&mut a, |_| {});
    for down in [1, 2, 3] {
        model.borrow_mut().set(0,0x810,down);
        assert_eq!(off::long_power(&mut p), Ok(off::KeyAction::Held));
        assert!(!off::released(BADGE_KEYS, 0, 0x810, Ok(down)));
        assert!(model.borrow().writes.is_empty());
    }
    assert!(!off::released(jr510_pmic::BADGE_SUPPLY, 0, 0x810, Ok(0)));
    assert!(!off::released(BADGE_KEYS, 1, 0x810, Ok(0)));
    assert!(!off::released(BADGE_KEYS, 0, 0x811, Ok(0)));
    assert!(!off::released(BADGE_KEYS, 0, 0x810, Err(serve::Error::Timeout)));
    assert!(off::released(BADGE_KEYS, 0, 0x810, Ok(4)));
    assert_eq!(off::long_power(&mut p), Ok(off::KeyAction::Held));
    model.borrow_mut().set(0,0x810,4);
    assert_eq!(off::long_power(&mut p), Ok(off::KeyAction::Armed));
    assert_eq!(model.borrow().writes, [(0,0x843,0), (0,0x842,4), (0,0x843,0x80)]);
}

#[test]
fn lost_prepare_reply_restores_the_old_action_and_preserves_control_bits() {
    for old in [0xb1, 0xb4, 0xb7, 0xb8] {
        let (mut a, model) = phone_with_reason();
        for (addr, value) in [(0x804,1), (0x805,4), (0x810,0), (0x880,0xe4),
                              (0x85a,old), (0x85b,0x82)] {
            model.borrow_mut().set(0,addr,value);
        }
        let mut p = off::Pmic(&mut a, |_| {});
        let changed = off::prepare(&mut p, jr510_pmic::BADGE_OFF, 1).unwrap();
        changed.restore(&mut p).unwrap();
        if old == 0xb4 {
            assert!(model.borrow().writes.is_empty());
        } else {
            assert_eq!(model.borrow().writes, [(0,0x85b,2), (0,0x85a,0xb4), (0,0x85b,0x82),
                                               (0,0x85b,2), (0,0x85a,old), (0,0x85b,0x82)]);
        }
    }
}

#[test]
fn init_refuses_before_any_stop_and_never_retries_prepare() {
    use power::{authorize, Refusal};
    for (badge, pid, shell) in [(1, 17, 17), (42, 18, 17), (42, 0, 0)] {
        assert_eq!(authorize(badge, pid, shell, 42, true, || panic!()), Err(Refusal::Caller));
    }
    assert_eq!(authorize(42, 17, 17, 42, false, || panic!()), Ok(()));
    for reply in [None, Some(false), Some(true)] {
        let mut calls = 0;
        let result = authorize(42, 17, 17, 42, true, || {
            calls += 1;
            reply == Some(true)
        });
        assert_eq!(calls, 1);
        assert_eq!(result, if reply == Some(true) { Ok(()) } else { Err(Refusal::Prepare) });
    }
}

#[path = "../spmi_pmic/src/pll.rs"]
mod pll;

#[test]
fn pll_observations_are_bounded_and_skip_missed_deadlines() {
    let mut p = pll::Probe::new();
    assert_eq!(p.sample(1999, |_| panic!()), None);
    let mut seen = Vec::new();
    let sample = p.sample(12000, |a| {
        seen.push(a);
        Some(match a as u8 { 4 => 4, 5 => 0x47, 0x46 => 128, 8 => 129, _ => panic!() })
    });
    assert_eq!(sample, Some(Ok([0x04478081; 4])));
    assert_eq!(seen, [0x4b04,0x4b05,0x4b46,0x4b08,0x4104,0x4105,0x4146,0x4108,0x4204,0x4205,0x4246,0x4208,0x5104,0x5105,0x5146,0x5108]);
    assert_eq!(p.sample(15999, |_| panic!()), None);
    assert_eq!(p.sample(45000, |_| Some(0x21)), Some(Ok([0x21212121; 4])));
    assert!(!p.active());
    assert_eq!(p.sample(60000, |_| panic!()), None);
}

#[test]
fn unknown_regulator_or_read_failure_retires_the_probe() {
    for value in [Some(0), Some(0xff), None] {
        let mut p = pll::Probe::new();
        assert_eq!(p.sample(2000, |a| if a < 0x4200 || a >= 0x4b00 { Some(4) } else { value }), Some(Err(0x4204)));
        assert!(!p.active());
        assert_eq!(p.sample(28000, |_| panic!()), None);
    }
}

#[test]
fn supply_has_one_read_and_no_writes() {
    use jr510_pmic::*;
    for a in 0..=u16::MAX {
        assert_eq!(may_read(BADGE_SUPPLY, 0, a), a == PON_RT);
        assert!(!may_read(BADGE_SUPPLY, 1, a));
        assert!(!may_write(BADGE_SUPPLY, 0, a, 0));
    }
    assert_eq!(cable(0xff), None);
    assert_eq!(cable(0), Some(false));
    assert_eq!(cable(3), Some(false));
    assert_eq!(cable(4), Some(true));
    assert_eq!(cable(5), Some(true));
}

#[test]
fn init_rechecks_charge_age_order_and_cable_before_preparing_shutdown() {
    use power::critical;
    assert!(critical(40000, 35000, 40000, 3, 3450, false));
    assert!(critical(40000, 40000, 40000, 0, 3450, false));
    assert!(!critical(40000, 35000, 40000, 1, 3450, true));
    assert!(!critical(40000, 35000, 40000, 4, 3450, false));
    assert!(!critical(40000, 35000, 40000, 1, 0, false));
    assert!(!critical(40000, 30000, 40000, 1, 3450, false));
    assert!(!critical(40000, 40000, 35000, 1, 3450, false));
    assert!(!critical(40000, 35000, 40001, 1, 3450, false));
}

#[test]
fn the_operator_can_ask_again_after_a_held_button_or_an_automatic_attempt() {
    let mut attempted = false;
    for automatic in [false, false, true, false, false] {
        assert!(power::begin_prepare(automatic, &mut attempted));
    }
    assert!(attempted);
    assert!(!power::begin_prepare(true, &mut attempted));
    assert!(power::begin_prepare(false, &mut attempted));
}

#[test]
fn a_failed_recheck_does_not_spend_the_automatic_attempt() {
    let mut attempted = false;
    for (sample, external) in [(0, false), (10000, true)] {
        assert!(!(power::critical(10000, 10000, sample, 2, 3800, external)
            && power::begin_prepare(true, &mut attempted)));
    }
    assert!(!attempted);
    assert!(power::critical(50000, 50000, 50000, 2, 3800, false));
    assert!(power::begin_prepare(true, &mut attempted));
    assert!(!power::begin_prepare(true, &mut attempted));
}
