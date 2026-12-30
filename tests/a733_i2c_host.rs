// 205-DRV-0143. A model of one DRV-mode packet on Orange Pi 4 Pro, with no hardware access.
#[path = "../common/sunxi_i2c_clients.rs"]
mod sunxi_i2c_clients;
#[path = "../sunxi_i2c/src/twi.rs"]
mod twi;
#[path = "../sunxi_i2c/src/serve.rs"]
mod serve;
#[path = "../sunxi_i2c/src/a733.rs"]
mod a733;

use serve::{Engine, Error};
use sunxi_i2c_clients::{A733_R_TWI2 as BUS, BADGE_HYM8563 as BADGE};
const DATA: [u8; 9] = [0, 0, 0x59, 0x30, 7, 0x13, 0, 0x12, 0x26];

#[derive(Default)]
struct Model {
    ns: u64,
    control: u32,
    divider: u32,
    flags: u32,
    reads: usize,
    writes: Vec<(usize, u32)>,
    until: u64,
    now_stuck: bool,
    short: bool,
    extra: bool,
    stuck: bool,
    late: bool,
    error: Option<u32>,
    drv_error: Option<u32>,
    starts: u32,
    drained: usize,
    // The packet expected: (TARGET, FORMAT, TX, the bytes) ; None is the HYM8563 snapshot.
    packet: Option<(u32, u32, u32, &'static [u8])>,
    // A write packet's second byte, the register's new value.
    value: Option<u32>,
}

impl twi::Regs for Model {
    fn now_ns(&mut self) -> u64 {
        if !self.now_stuck { self.ns = self.ns.wrapping_add(1000); }
        self.ns
    }

    fn read(&mut self, offset: usize) -> u32 {
        self.reads += 1;
        match offset {
            0x10 => self.error.unwrap_or(0xf8),
            0x200 => self.control,
            0x210 => self.divider | if self.stuck { 0x40 } else { 0xc0 },
            0x214 => {
                if self.control & (1 << 31) != 0 && self.ns >= self.until {
                    self.control = 0xff01 | self.drv_error.unwrap_or(0) << 16;
                    self.flags = if self.error.is_some() || self.drv_error.is_some() { 3 } else { 1 };
                }
                self.flags
            }
            0x21c if self.flags & 1 != 0 && self.ns >= self.until + 3000 => {
                let len = self.data().len() + self.extra as usize - self.short as usize;
                ((len - self.drained) as u32) << 16
            }
            0x21c => 0,
            0x304 => {
                assert!(self.ns >= self.until + 3000);
                let b = self.data()[self.drained];
                self.drained += 1;
                if self.late && self.drained == self.data().len() { self.flags |= 2; }
                b as u32
            }
            _ => panic!("unexpected read at {offset:x}"),
        }
    }

    fn write(&mut self, offset: usize, value: u32) {
        self.writes.push((offset, value));
        match offset {
            0x200 => {
                if self.control == 0xff03 { assert!(self.now_stuck || self.ns >= self.until); }
                self.control = value;
                match value {
                    0 | 0xff01 => {}
                    0xff03 => { self.until = self.ns + 5000; }
                    0x8000_ff01 => {
                        let (target, format, tx, _) = self.packet.unwrap_or((0xa300, 0x10009, 0, &DATA));
                        let mut packet = vec![(0x204, 1), (0x208, target), (0x20c, format), (0x300, tx)];
                        packet.extend(self.value.map(|v| (0x300, v)));
                        packet.push((0x200, 0x8000_ff01));
                        assert!(self.writes.ends_with(&packet));
                        assert_eq!(self.divider, 0x20500);
                        assert_eq!(self.flags, 0);
                        self.until = self.ns + 300_000;
                        self.starts += 1;
                    }
                    _ => panic!("unexpected mode {value:x}"),
                }
            }
            0x204 | 0x208 | 0x20c | 0x300 => {}
            0x210 => self.divider = value,
            0x214 => { assert_eq!(value, 15); self.flags &= !value; }
            0x218 => assert!(matches!(value, 0 | 0x200000)),
            0x21c => { assert_eq!(value, 0x400020); self.drained = 0; }
            _ => panic!("unexpected write at {offset:x}"),
        }
    }
}

impl Model {
    fn data(&self) -> &'static [u8] { self.packet.map_or(&DATA[..], |p| p.3) }
}

fn read(model: &mut a733::Controller<Model>, out: &mut [u8; 32]) -> Result<usize, Error> {
    serve::transfer(model, BUS, BADGE, 0x51, &[0], 9, out)
}

#[test]
fn two_packets_wait_for_the_bytes_even_after_done() {
    let mut c = a733::Controller(Model { flags: 3, ..Model::default() }, None);
    for count in 1..=2 {
        let mut out = [99; 32];
        assert_eq!(read(&mut c, &mut out), Ok(9));
        assert_eq!(out[..9], DATA);
        assert_eq!(out[9..], [99; 23]);
        assert_eq!(c.0.starts, count);
        assert_eq!(c.0.flags, 0);
    }
}

#[test]
fn only_the_calendar_selector_and_length_reach_registers() {
    let mut c = a733::Controller(Model::default(), None);
    let mut out = [99; 32];
    for (bus, badge, address, write, size) in [
        (BUS, 0, 0x51, &[0][..], 9), (BUS, 1, 0x51, &[0], 9),
        (BUS, 2, 0x1a, &[0], 9), (BUS + 0x400, 2, 0x51, &[0], 9),
        (BUS, 2, 0x51, &[1], 9), (BUS, 2, 0x51, &[], 9),
        (BUS, 2, 0x51, &[0], 8), (BUS, 2, 0x51, &[0], 10),
        (BUS, 2, 0x51, &[0, 0], 9), (BUS, 2, 0x51, &[0], 0),
    ] {
        assert_eq!(serve::transfer(&mut c, bus, badge, address, write, size, &mut out), Err(Error::Denied));
    }
    assert!(c.probe(0x51).is_err());
    assert!(c.transfer(0x51, &[0x02], &mut out[..9]).is_err());
    assert_eq!(c.0.reads, 0);
    assert!(c.0.writes.is_empty());
    assert_eq!(out, [99; 32]);
}

#[test]
fn error_wins_over_done_and_a_new_request_can_recover() {
    for (code, fault) in [(0x20, Error::AddressNack), (0x48, Error::AddressNack),
        (0x38, Error::Arbitration), (0x30, Error::DataNack), (0, Error::Bus)] {
        let mut c = a733::Controller(Model { error: Some(code), ..Model::default() }, None);
        let mut out = [99; 32];
        assert_eq!(read(&mut c, &mut out), Err(fault));
        assert_eq!(out, [99; 32]);
        assert_eq!(c.0.drained, 0);
        assert_eq!(c.0.control, 0xff01);
        c.0.error = None;
        assert_eq!(read(&mut c, &mut out), Ok(9));
    }
}

#[test]
fn packet_status_survives_an_idle_byte_engine_but_does_not_mask_a_byte_fault() {
    for (byte, drv, expected) in [(None, 1, Error::Timeout), (None, 0x48, Error::AddressNack),
        (Some(0x38), 1, Error::Arbitration), (None, 0, Error::Bus)] {
        let mut c = a733::Controller(Model { error: byte, drv_error: Some(drv), ..Model::default() }, None);
        let mut out = [99; 32];
        assert_eq!(read(&mut c, &mut out), Err(expected));
        assert_eq!(c.0.drained, 0);
        assert_eq!(c.0.control, 0xff01);
        assert_eq!(out, [99; 32]);
    }
}

#[test]
fn first_error_is_captured_before_reset_and_only_once() {
    fn capture(e: twi::Fault, regs: [u32; 5]) {
        assert_eq!(e, twi::Fault::AddressNack);
        assert_eq!(regs, [0xff01, 0x205c0, 0, 3, 0x20]);
    }
    let mut c = a733::Controller(Model { error: Some(0x20), ..Model::default() }, Some(capture));
    let mut out = [99; 32];
    assert_eq!(read(&mut c, &mut out), Err(Error::AddressNack));
    assert!(c.1.is_none());
    assert_eq!(c.0.flags, 0);
    c.0.error = Some(0x38);
    assert_eq!(read(&mut c, &mut out), Err(Error::Arbitration));
    assert_eq!(c.0.drained, 0);
    assert_eq!(out, [99; 32]);
}

#[test]
fn no_partial_or_unconfirmed_data_is_returned() {
    for (model, error, starts) in [
        (Model { short: true, ..Model::default() }, Error::Timeout, 1),
        (Model { extra: true, ..Model::default() }, Error::Bus, 1),
        (Model { late: true, ..Model::default() }, Error::Bus, 1),
        (Model { stuck: true, ..Model::default() }, Error::Timeout, 0),
        (Model { now_stuck: true, ..Model::default() }, Error::Timeout, 0),
    ] {
        let mut c = a733::Controller(model, None);
        let mut out = [99; 32];
        assert_eq!(read(&mut c, &mut out), Err(error));
        assert_eq!(out, [99; 32]);
        assert_eq!(c.0.starts, starts);
        assert!(c.0.ns < 11_000_000);
    }
}

// 205-KRN-0389: the AXP8191 on S_TWI0, one byte of 0x21, 0x2E or 0x2F at a time, and nothing else, with its own badge.
#[test]
fn the_pmic_badge_reads_only_its_three_registers_one_byte_each() {
    use sunxi_i2c_clients::{A733_S_TWI0 as PMIC_BUS, BADGE_AXP8191 as PMIC};
    for (register, value) in [(0x21u8, 0xbeu8), (0x2e, 0x0d), (0x2f, 0x0d)] {
        let bytes: &'static [u8] = Box::leak(Box::new([value]));
        let model = Model { packet: Some((0x36 << 9 | 1 << 8, 1 << 16 | 1, register as u32, bytes)), ..Model::default() };
        let mut c = a733::Controller(model, None);
        let mut out = [99; 32];
        assert_eq!(serve::transfer(&mut c, PMIC_BUS, PMIC, 0x36, &[register], 1, &mut out), Ok(1));
        assert_eq!(out[0], value);
        assert_eq!(out[1..], [99; 31]);
    }
    let mut c = a733::Controller(Model::default(), None);
    let mut out = [99; 32];
    for (bus, badge, address, write, size) in [
        (PMIC_BUS, PMIC, 0x36, &[0x20][..], 1), (PMIC_BUS, PMIC, 0x36, &[0x21], 2), (PMIC_BUS, PMIC, 0x36, &[0x21, 0x01], 1),
        (PMIC_BUS, PMIC, 0x34, &[0x21], 1), (BUS, PMIC, 0x36, &[0x21], 1), (PMIC_BUS, BADGE, 0x36, &[0x21], 1),
        (PMIC_BUS, PMIC, 0x36, &[], 1), (PMIC_BUS, PMIC, 0x36, &[0x2e], 0), (PMIC_BUS, 0, 0x36, &[0x21], 1),
    ] {
        assert_eq!(serve::transfer(&mut c, bus, badge, address, write, size, &mut out), Err(Error::Denied));
    }
    assert_eq!(c.0.writes, []);
    assert_eq!(out, [99; 32]);
}

// 205-KRN-0399: the ES8389 on TWI7, one register read or one written at a time, with its own badge and nothing else.
#[test]
fn the_codec_badge_reads_and_writes_one_register_at_a_time() {
    use sunxi_i2c_clients::{A733_S_TWI0, A733_TWI7 as CODEC_BUS, BADGE_AXP8191, BADGE_ES8389 as CODEC};
    let model = Model { packet: Some((0x10 << 9 | 1 << 8, 1 << 16 | 1, 0xfd, &[0x83])), ..Model::default() };
    let mut c = a733::Controller(model, None);
    let mut out = [99; 32];
    assert_eq!(serve::transfer(&mut c, CODEC_BUS, CODEC, 0x10, &[0xfd], 1, &mut out), Ok(1));
    assert_eq!((out[0], &out[1..]), (0x83, &[99; 31][..]));
    // A write: the read bit clear, one address byte and one data byte, both in the TX FIFO before the start.
    let write = |model: Model| {
        let mut c = a733::Controller(Model { packet: Some((0x10 << 9, 1 << 16 | 1, 0x46, &[])), value: Some(0xbf), ..model }, None);
        let mut out = [99; 32];
        let answer = serve::transfer(&mut c, CODEC_BUS, CODEC, 0x10, &[0x46, 0xbf], 0, &mut out);
        assert_eq!((out, c.0.drained), ([99; 32], 0));
        (answer, c.0.starts, c.0.flags, c.0.control)
    };
    assert_eq!(write(Model::default()), (Ok(0), 1, 0, 0xff01));
    for (code, error) in [(0x20, Error::AddressNack), (0x30, Error::DataNack), (0x38, Error::Arbitration)] {
        assert_eq!(write(Model { error: Some(code), ..Model::default() }), (Err(error), 1, 0, 0xff01));
    }
    assert_eq!(write(Model { stuck: true, ..Model::default() }), (Err(Error::Timeout), 0, 0, 0xff01));
    let mut c = a733::Controller(Model::default(), None);
    for (bus, badge, address, write, size) in [
        (CODEC_BUS, CODEC, 0x10, &[][..], 0), (CODEC_BUS, CODEC, 0x10, &[], 1), (CODEC_BUS, CODEC, 0x10, &[0x46], 0),
        (CODEC_BUS, CODEC, 0x10, &[0x46], 2), (CODEC_BUS, CODEC, 0x10, &[0x46, 1], 1), (CODEC_BUS, CODEC, 0x10, &[0x46, 1, 2], 0),
        (CODEC_BUS, CODEC, 0x11, &[0x46], 1), (A733_S_TWI0, CODEC, 0x10, &[0x46], 1), (A733_S_TWI0, CODEC, 0x36, &[0x21], 1),
        (CODEC_BUS, BADGE_AXP8191, 0x10, &[0x46], 1), (CODEC_BUS, BADGE, 0x10, &[0x46], 1), (CODEC_BUS, 0, 0x10, &[0x46, 1], 0),
    ] {
        assert_eq!(serve::transfer(&mut c, bus, badge, address, write, size, &mut out), Err(Error::Denied), "{bus:x} {badge} {address:x} {write:x?} {size}");
    }
    assert_eq!(c.0.writes, []);
}

// 205-KRN-0399: the codec's rail, for init's badge: two registers read, and one write of one value.
#[test]
fn the_codec_rail_badge_writes_one_value_only() {
    use sunxi_i2c_clients::{A733_S_TWI0 as PMIC_BUS, BADGE_AXP8191, BADGE_ES8389, BADGE_ES8389_RAIL as RAIL};
    for (register, value) in [(0x21u8, 0xbcu8), (0x2d, 0x0d)] {
        let bytes: &'static [u8] = Box::leak(Box::new([value]));
        let mut c = a733::Controller(Model { packet: Some((0x36 << 9 | 1 << 8, 1 << 16 | 1, register as u32, bytes)), ..Model::default() }, None);
        let mut out = [99; 32];
        assert_eq!(serve::transfer(&mut c, PMIC_BUS, RAIL, 0x36, &[register], 1, &mut out), Ok(1));
        assert_eq!(out[0], value);
    }
    let mut c = a733::Controller(Model { packet: Some((0x36 << 9, 1 << 16 | 1, 0x21, &[])), value: Some(0xbe), ..Model::default() }, None);
    let mut out = [99; 32];
    assert_eq!(serve::transfer(&mut c, PMIC_BUS, RAIL, 0x36, &[0x21, 0xbe], 0, &mut out), Ok(0));
    assert_eq!(c.0.starts, 1);
    let mut c = a733::Controller(Model::default(), None);
    for value in (0..=0xffu8).filter(|v| *v != 0xbe) {
        assert_eq!(serve::transfer(&mut c, PMIC_BUS, RAIL, 0x36, &[0x21, value], 0, &mut out), Err(Error::Denied), "{value:#x}");
    }
    for register in (0..=0xffu8).filter(|r| *r != 0x21) {
        assert_eq!(serve::transfer(&mut c, PMIC_BUS, RAIL, 0x36, &[register, 0xbe], 0, &mut out), Err(Error::Denied), "{register:#x}");
    }
    for (bus, badge, address, write, size) in [
        (PMIC_BUS, RAIL, 0x36, &[0x20][..], 1), (PMIC_BUS, RAIL, 0x36, &[0x2e], 1), (PMIC_BUS, RAIL, 0x36, &[0x21], 2), (PMIC_BUS, RAIL, 0x36, &[0x21], 0),
        (PMIC_BUS, RAIL, 0x36, &[], 1), (PMIC_BUS, RAIL, 0x36, &[0x21, 0xbe], 1), (PMIC_BUS, RAIL, 0x36, &[0x21, 0xbe, 0], 0),
        (PMIC_BUS, RAIL, 0x34, &[0x21, 0xbe], 0), (BUS, RAIL, 0x36, &[0x21, 0xbe], 0), (PMIC_BUS, BADGE_AXP8191, 0x36, &[0x21, 0xbe], 0),
        (PMIC_BUS, BADGE_ES8389, 0x36, &[0x21, 0xbe], 0), (PMIC_BUS, BADGE, 0x36, &[0x21, 0xbe], 0), (PMIC_BUS, 0, 0x36, &[0x21, 0xbe], 0),
    ] {
        assert_eq!(serve::transfer(&mut c, bus, badge, address, write, size, &mut out), Err(Error::Denied), "{bus:x} {badge} {address:x} {write:x?} {size}");
    }
    assert_eq!(c.0.writes, []);
}

#[path = "../common/a733_rails.rs"]
mod rails;

// 205-KRN-0399: BLDO4 is switched on from one state of the switches and at 1.8 V, or nothing is written.
#[test]
fn the_codec_rail_is_switched_from_the_known_state_only() {
    use rails::{codec_rail, CodecRail::*};
    assert_eq!((codec_rail(0xbc, 0x0d), codec_rail(0xbe, 0x0d)), (SwitchOn, On));
    for switches in (0..=0xffu8).filter(|s| !matches!(s, 0xbc | 0xbe)) { assert_eq!(codec_rail(switches, 0x0d), Refused, "{switches:#x}"); }
    for selector in (0..=0x1fu8).filter(|s| *s != 0x0d) { assert_eq!((codec_rail(0xbc, selector), codec_rail(0xbe, selector)), (Refused, Refused), "{selector:#x}"); }
    assert_eq!(rails::SWITCHES_CODEC, rails::SWITCHES_BOOT | 1 << 1);
    assert_eq!(sunxi_i2c_clients::ES8389_RAIL_ON, [rails::CODEC_REGISTERS[0], rails::SWITCHES_CODEC]);
    assert_eq!(sunxi_i2c_clients::ES8389_RAIL_REGISTERS, rails::CODEC_REGISTERS);
    assert!(rails::ready(rails::SWITCHES_CODEC, 0x0d, 0x0d), "the radio's rails stay as they were");
}

// 205-KRN-0389: the radio's two supplies, as the board's Linux read them on 2026-12-16 (0x21 = 0xBE, 0x2E = 0x2F = 0x0D).
#[test]
fn the_radio_starts_only_on_both_rails_on_at_1_8_volts() {
    assert!(rails::ready(0xbe, 0x0d, 0x0d));
    assert_eq!(rails::read(0xbe, 0x0d, 0x0d), (1_800_000, 1_800_000));
    assert!(!rails::ready(0xbe & !(1 << 2), 0x0d, 0x0d), "BLDO5 off");
    assert!(!rails::ready(0xbe & !(1 << 3), 0x0d, 0x0d), "CLDO1 off");
    assert!(!rails::ready(0xbe, 0x1c, 0x0d), "BLDO5 at 3.3 V");
    assert!(!rails::ready(0xbe, 0x0d, 0x0c), "CLDO1 at 1.7 V");
    assert_eq!(rails::microvolts(0x1d), Some(3_400_000));
    assert_eq!(rails::microvolts(0x1e), None);
    assert_eq!(rails::read(0x0c, 0x1f, 0x00), (0, 500_000));
    assert_eq!(sunxi_i2c_clients::AXP8191_REGISTERS, rails::REGISTERS);
}
