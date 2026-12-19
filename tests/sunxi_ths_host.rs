//! sunxi_ths (100004-DRV-0147) against a model of the H616's THS registers written from Linux v6.12's sun8i_thermal.c
//! (the H6 family's layout, the H616's constants): the setup and its read-back, a gated block, the conversion, the
//! factory calibration from the SID's bytes (sensor 3's count split over three nibbles, an out-of-range value left),
//! the calibration words' halves, and the Zero 3's tree naming the node. A model, not the chip: it says nothing of a board
//! (MC-12.1).
#![allow(dead_code)]
#[path = "../sunxi_ths/src/ths.rs"]
mod ths;
#[path = "../sunxi_ths/src/a733.rs"]
mod a733;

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

// The A733 (205-DRV-0153): a model of its THS registers from the vendor's 5.15 sunxi_thermal.c, and the board's own values.
// `samples`: bits the converter sets in the status before each of its reads, one entry a read.
struct A733Model { regs: [u32; 64], gated: bool, stuck: Option<usize>, writes: Vec<(usize, u32)>, samples: Vec<u32> }
impl A733Model { fn new() -> Self { Self { regs: [0; 64], gated: false, stuck: None, writes: Vec::new(), samples: Vec::new() } } }
impl Bus for &mut A733Model {
    fn read(&mut self, offset: usize) -> u32 {
        if offset == a733::DATA_STATUS && !self.samples.is_empty() { self.regs[offset / 4] |= self.samples.remove(0); }
        if self.gated { 0 } else { self.regs[offset / 4] }
    }
    fn write(&mut self, offset: usize, value: u32) {
        self.writes.push((offset, value));
        if self.gated || self.stuck == Some(offset) { return; }
        // The sample status clears the bits written, as the board showed (0x20 read 0 after 0x1F was written).
        if offset == a733::DATA_STATUS { self.regs[offset / 4] &= !value; } else { self.regs[offset / 4] = value; }
    }
}

// The Orange Pi 4 Pro on 2026-12-16 under Linux 5.15.147-sun60iw2: its SID words at 0x03006244, the calibration words Linux
// wrote at 0x025220A0, and five counts read with the temperatures sysfs gave for them in the same second.
const BOARD_SID: [u32; 3] = [0x5A95_B0FE, 0x7965_95F9, 0x0000_0495];
const BOARD_CALIB: [u32; 3] = [0x07EE_07EF, 0x07F9_07F3, 0x0000_07EB];
const BOARD_COUNTS: [(u32, i32); 5] = [(0x71A, 62_248), (0x772, 56_792), (0x74E, 59_024), (0x6D6, 64_015), (0x76B, 57_226)];

fn sid_bytes(w: [u32; 3]) -> [u8; 12] { let mut b = [0u8; 12]; for i in 0..3 { b[4 * i..4 * i + 4].copy_from_slice(&w[i].to_le_bytes()); } b }

#[test]
fn a733_setup_is_linuxs_in_order_and_read_back() {
    let mut m = A733Model::new();
    let _t = a733::A733::start(&mut m).expect("starts");
    assert_eq!(m.writes, vec![(0x00, 0x01DF_002F), (0x30, 0x5), (0x08, 0x0001_C000), (0x20, 0x1F), (0x04, 0x1F)], "the registers Linux left on the board");
    let mut m = A733Model::new();
    m.gated = true;
    assert_eq!(a733::A733::start(&mut m).err(), Some(Fault::Unclocked));
    let mut m = A733Model::new();
    m.stuck = Some(a733::PERIOD);
    assert_eq!(a733::A733::start(&mut m).err(), Some(Fault::Readback { offset: 0x08, wrote: 0x0001_C000, read: 0 }));
    // The status register is written to clear it, never read back: its 0 after the write is no fault.
    let mut m = A733Model::new();
    m.regs[a733::DATA_STATUS / 4] = 0x1F;
    assert!(a733::A733::start(&mut m).is_ok());
    assert_eq!(m.regs[a733::DATA_STATUS / 4], 0);
}

#[test]
fn a733_new_samples_are_the_status_bits_cleared_by_writing_them() {
    let mut m = A733Model::new();
    m.samples = vec![0, 0x3D]; // bit 5 is no sensor's
    let mut t = a733::A733::start(&mut m).unwrap();
    assert_eq!(t.sampled(), 0, "nothing sampled yet");
    assert_eq!(t.sampled(), 0x1D);
    drop(t);
    assert_eq!(m.writes.last(), Some(&(a733::DATA_STATUS, 0x1D)), "the five sensors' bits written back");
    assert_eq!(m.regs[a733::DATA_STATUS / 4], 0x20);
}

#[test]
fn a733_counts_convert_as_linux_converted_them_on_the_board() {
    for (count, mc) in BOARD_COUNTS { assert_eq!(a733::millicelsius(count), mc, "count {count:#x}"); }
    // The two lines meet at 1769: 1770 is the first line's, 1769 the second's.
    assert_eq!(a733::millicelsius(1770), (1770 - 2822) * -62);
    assert_eq!(a733::millicelsius(1769), (1769 - 2835) * -59);
    assert!(a733::millicelsius(1700) > a733::millicelsius(1900), "fewer counts are hotter");
    assert!(!a733::plausible(0) && !a733::plausible(0xFFF) && !a733::plausible(1) && a733::plausible(0x71A));
}

#[test]
fn a733_calibration_from_the_boards_sid_is_what_linux_wrote() {
    let c = a733::calibrations(sid_bytes(BOARD_SID)).expect("factory data");
    assert_eq!(c, [0x7EF, 0x7EE, 0x7F3, 0x7F9, 0x7EB].map(a733::Calibration::Set));
    let mut m = A733Model::new();
    let mut t = a733::A733::start(&mut m).unwrap();
    assert_eq!(t.calibrate(&c), Ok(BOARD_CALIB));
    // Each sensor's factory count comes from its own bits: flipping one bit of sensor 4's moves it alone.
    let mut other = BOARD_SID;
    other[2] ^= 1;
    let o = a733::calibrations(sid_bytes(other)).unwrap();
    assert_eq!(&o[..4], &c[..4]);
    assert_ne!(o[4], c[4]);
}

#[test]
fn a733_without_factory_data_or_out_of_range_the_temperature_is_unknown() {
    assert_eq!(a733::calibrations(sid_bytes([0x5A95_B000, 0x7965_95F9, 0x495])), None, "no factory temperature");
    // Sensor 0's factory count of 1 is far from its factory temperature: out of the 12-bit range.
    let c = a733::calibrations(sid_bytes([0x0000_10FE, 0x7965_95F9, 0x495])).unwrap();
    assert!(matches!(c[0], a733::Calibration::OutOfRange(v) if v < 0));
    let mut m = A733Model::new();
    m.regs[a733::CALIB / 4] = 0xF000_0000;
    let mut t = a733::A733::start(&mut m).unwrap();
    let words = t.calibrate(&c).unwrap();
    assert_eq!(words[0] & 0xFFF, 0, "sensor 0's half left alone");
    assert_eq!(words[0] & 0xF000_0000, 0xF000_0000, "bits outside the fields kept");
    let mut m = A733Model::new();
    m.stuck = Some(a733::CALIB + 4);
    let mut t = a733::A733::start(&mut m).unwrap();
    assert_eq!(t.calibrate(&a733::calibrations(sid_bytes(BOARD_SID)).unwrap()), Err(2), "a half that does not take its value is named");
}

#[test]
fn a733_trips_reached_and_left_once_with_hysteresis() {
    let mut w = a733::Watch::default();
    let all = 0x1F;
    let at = |cpu_big: i32| [Some(cpu_big), Some(40_000), Some(40_000), Some(40_000), Some(40_000)];
    assert_eq!(w.poll(all, at(69_000)).reached, 0);
    assert_eq!(w.poll(all, at(70_500)).reached, 1 << 0, "the big CPUs' 70 C passive trip");
    assert_eq!(w.poll(all, at(71_000)).reached, 0, "not again");
    assert_eq!(w.poll(all, at(68_000)).left, 0, "within the hysteresis");
    assert_eq!(w.poll(all, at(66_900)).left, 1 << 0);
    // An unknown temperature neither reaches nor leaves a trip.
    assert_eq!(w.poll(all, [None, Some(40_000), Some(40_000), Some(40_000), Some(40_000)]), a733::Change::default());
    // The GPU's passive trip is at 60 C.
    assert_eq!(w.poll(all, [Some(40_000), Some(40_000), Some(40_000), Some(40_000), Some(61_000)]).reached, 1 << 8);
}

#[test]
fn a733_a_critical_trip_asks_once_after_three_polls() {
    let mut w = a733::Watch::default();
    let hot = [Some(40_000), Some(40_000), Some(40_000), Some(111_000), Some(40_000)];
    let cool = [Some(40_000); 5];
    let mut asked = vec![];
    for mc in [hot, hot, cool, hot, hot, hot, hot, hot] { asked.push(w.poll(0x1F, mc).critical); }
    assert_eq!(asked, [false, false, false, false, false, true, false, false], "a cool poll restarts the count; asked once");
}

#[test]
fn a733_a_sensor_without_new_samples_is_stale_and_acts_on_no_trip() {
    let mut w = a733::Watch::default();
    let hot = [Some(111_000); 5];
    let mut changes = vec![];
    // Only the DDR sensor (bit 1) keeps sampling.
    for _ in 0..a733::STALE_POLLS + 3 { changes.push(w.poll(0x02, hot)); }
    assert_eq!(changes.iter().filter_map(|c| c.stale).collect::<Vec<_>>(), vec![0x1D], "one line when the four go quiet");
    assert_eq!(w.stale(), 0x1D);
    // Stale sensors act on no trip; the DDR's own critical trip still counts.
    assert!(changes[..3].iter().any(|c| c.critical), "three hot polls of every sensor before they went quiet");
    let mut w = a733::Watch::default();
    for _ in 0..a733::STALE_POLLS { w.poll(0, hot); }
    assert!((0..5).all(|_| !w.poll(0, hot).critical), "no sensor sampling: no restart");
    assert_eq!(w.poll(0x1F, [Some(40_000); 5]).stale, Some(0));
}

#[test]
fn a733_sid_argument_is_24_hex_digits() {
    assert_eq!(a733::parse_sid("feb0955af995657995040000"), Some(sid_bytes(BOARD_SID)));
    assert_eq!(a733::parse_sid("feb0955af9956579"), None);
    assert_eq!(a733::parse_sid("feb0955af99565799504000g"), None);
}
