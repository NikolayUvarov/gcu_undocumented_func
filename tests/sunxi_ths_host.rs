//! sunxi_ths (100004-DRV-0147) against a model of the H616's THS registers written from Linux v6.12's sun8i_thermal.c
//! (the H6 family's layout, the H616's constants): the setup and its read-back, a gated block, the conversion, the
//! factory calibration from the SID's bytes (sensor 3's count split over three nibbles, an out-of-range value left),
//! the calibration words' halves, and the Zero 3's tree naming the node. A model, not the chip: it says nothing of a board
//! (MC-12.1).
#![allow(dead_code)]
#[path = "../sunxi_ths/src/ths.rs"]
mod ths;

use ths::{Bus, Calibration, Fault, Ths};

struct Model { regs: [u32; 64], gated: bool, stuck: Option<usize>, writes: Vec<(usize, u32)> }
impl Model {
    fn new() -> Self { Self { regs: [0; 64], gated: false, stuck: None, writes: Vec::new() } }
}
impl Bus for &mut Model {
    fn read(&mut self, offset: usize) -> u32 { if self.gated { 0 } else { self.regs[offset / 4] } }
    fn write(&mut self, offset: usize, value: u32) {
        self.writes.push((offset, value));
        if self.gated || self.stuck == Some(offset) { return; }
        if offset == ths::DATA_STATUS { self.regs[offset / 4] &= !value; } else { self.regs[offset / 4] = value; }
    }
}

// The count a sensor gives at `mc`, as the conversion inverts it (rounded to the nearest count).
fn count_at(mc: i32) -> u32 { ((263_655 - mc) as f64 / 81.0).round() as u32 }

fn sid(factory_tenths: u16, counts: [u32; 4]) -> [u8; 8] {
    let c = [factory_tenths,
        (counts[0] | (counts[3] & 0xF) << 12) as u16,
        (counts[1] | (counts[3] >> 4 & 0xF) << 12) as u16,
        (counts[2] | (counts[3] >> 8 & 0xF) << 12) as u16];
    let mut b = [0u8; 8];
    for i in 0..4 { b[2 * i..2 * i + 2].copy_from_slice(&c[i].to_le_bytes()); }
    b
}

#[test]
fn the_setup_is_written_in_order_and_read_back() {
    let mut m = Model::new();
    let _ths = Ths::start(&mut m).expect("starts");
    let order: Vec<usize> = m.writes.iter().map(|w| w.0).collect();
    assert_eq!(order, [ths::CTRL0, ths::FILTER, ths::PERIOD, ths::ENABLE]);
    assert_eq!(m.regs[ths::CTRL0 / 4], 0x01DF_002F);
    assert_eq!(m.regs[ths::FILTER / 4], 0x5);
    assert_eq!(m.regs[ths::PERIOD / 4], 0x0016_D000);
    assert_eq!(m.regs[ths::ENABLE / 4], 0xF);
}

#[test]
fn a_gated_block_and_a_register_that_does_not_take_its_value_are_refused() {
    let mut m = Model::new();
    m.gated = true;
    assert_eq!(Ths::start(&mut m).err(), Some(Fault::Unclocked));
    let mut m = Model::new();
    m.stuck = Some(ths::PERIOD);
    assert_eq!(Ths::start(&mut m).err(), Some(Fault::Readback { offset: ths::PERIOD, wrote: 0x0016_D000, read: 0 }));
}

#[test]
fn counts_convert_as_linux_converts_the_h616s() {
    assert_eq!(ths::millicelsius(2657), 263_655 - 2657 * 81);
    assert_eq!(ths::millicelsius(2657), 48_438);
    assert!(ths::millicelsius(2400) > ths::millicelsius(2657), "fewer counts are hotter");
    assert!(ths::unconverted(0) && ths::unconverted(0xFFF) && !ths::unconverted(2657));
}

#[test]
fn the_factory_calibration_is_computed_per_sensor() {
    // Made at 25.0 °C: sensor 0 reads it, sensor 1 reads 10 °C hot, sensor 2 5 °C cold, sensor 3 (split) reads it.
    let counts = [count_at(25_000), count_at(35_000), count_at(20_000), count_at(25_000)];
    let c = ths::calibrations(sid(250, counts)).expect("factory data");
    let expect = |count: u32| 0x800 - (ths::millicelsius(count) - 25_000) * 10 / 810;
    for i in 0..4 { assert_eq!(c[i], Calibration::Set(expect(counts[i]) as u16), "sensor {}", i); }
    assert!(matches!(c[1], Calibration::Set(v) if v < 0x800) && matches!(c[2], Calibration::Set(v) if v > 0x800));
    // Sensor 3's count only from the three high nibbles: a change in one of them moves it.
    let other = ths::calibrations(sid(250, [counts[0], counts[1], counts[2], count_at(25_000) ^ 0x100])).unwrap();
    assert_ne!(other[3], c[3]);
    assert_eq!(&other[..3], &c[..3]);
}

#[test]
fn no_factory_data_and_out_of_range_values() {
    assert_eq!(ths::calibrations([0; 8]), None);
    let c = ths::calibrations(sid(250, [1, count_at(25_000), count_at(25_000), count_at(25_000)])).unwrap();
    assert!(matches!(c[0], Calibration::OutOfRange(v) if v < 0));
    assert!(matches!(c[1], Calibration::Set(_)));
}

#[test]
fn calibration_words_take_each_half_and_leave_an_out_of_range_sensor() {
    let mut m = Model::new();
    m.regs[ths::CALIB / 4] = 0xF000_F000; // bits outside the 12-bit fields are kept
    m.regs[ths::CALIB / 4 + 1] = 0x0ABC_0DEF;
    let mut t = Ths::start(&mut m).unwrap();
    t.calibrate(&[Calibration::Set(0x123), Calibration::Set(0x456), Calibration::OutOfRange(-5), Calibration::Set(0x789)]);
    drop(t);
    assert_eq!(m.regs[ths::CALIB / 4], 0xF456_F123);
    assert_eq!(m.regs[ths::CALIB / 4 + 1], 0x0789_0DEF);
}

#[test]
fn the_sensors_counts_and_their_status() {
    let mut m = Model::new();
    for i in 0..4 { m.regs[ths::DATA / 4 + i] = 0xF000 | (2600 + i as u32); }
    m.regs[ths::DATA_STATUS / 4] = 0x15; // bit 4 is not a sensor's
    let mut t = Ths::start(&mut m).unwrap();
    assert_eq!(t.raw(), [2600, 2601, 2602, 2603]);
    assert_eq!(t.sampled(), 0x5);
    drop(t);
    assert_eq!(m.regs[ths::DATA_STATUS / 4], 0x10);
}

#[test]
fn the_sid_argument() {
    assert_eq!(ths::parse_sid("0x0102030405060708"), Some([1, 2, 3, 4, 5, 6, 7, 8]));
    assert_eq!(ths::parse_sid("01020304050607"), None);
    assert_eq!(ths::parse_sid("010203040506070g"), None);
}

#[test]
fn the_zero_3s_tree_names_the_node() {
    let tree = include_bytes!("data/fdt/orangepi-zero3-h618.dtb");
    let name = ths::COMPATIBLE[0].as_bytes();
    assert!(tree.windows(name.len() + 1).any(|w| &w[..name.len()] == name && w[name.len()] == 0), "the Zero 3's tree has {}", ths::COMPATIBLE[0]);
    assert!(tree.windows(22).any(|w| w == b"thermal-sensor@5070400"));
}
