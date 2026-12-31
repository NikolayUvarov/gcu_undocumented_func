// Host tests of the transmit power data and of the power a TSSI reading stands for (550-DRV-0028): the production logic.
#[path = "../bcm_wifi/src/power.rs"]
mod power;

use power::{tssi, Hold, PowerData, START, STEPS, STRONGEST};

const DEFAULTS: PowerData = PowerData { max: [76; 3], a1: [-424; 3], b0: [5612; 3], b1: [-1393; 3], less: 4, antenna: [20, 26, 8] };

fn sprom(max: u16) -> Vec<u16> {
    let mut words = vec![0xFFFF; 220];
    for at in [0x60, 0x70, 0x80] { words[at..at + 4].copy_from_slice(&[0x3E00 | max, 0xFE58, 0x15EC, 0xFA8F]); }
    // The rates and the antennas as on the MacBook Pro: 48 and 54 Mbit/s 1 dB less; 5 and 6.5 dB, the third not given.
    words[0xA0..0xA4].copy_from_slice(&[0, 0, 0, 0x2200]);
    words[0x4F] = 0x8605;
    words
}

#[test]
fn the_estimate_is_the_formulas_at_every_step() {
    // Worked out apart from the driver, for the constants brcmsmac falls back to.
    let expected = [
        88, 87, 87, 87, 87, 86, 86, 86, 86, 85, 85, 85, 84, 84, 84, 83, 83, 83, 82, 82, 82, 81, 81, 80, 80, 79, 79, 78, 78, 77, 77, 76,
        75, 75, 74, 73, 72, 72, 71, 70, 69, 68, 67, 66, 65, 63, 62, 61, 59, 57, 56, 54, 52, 50, 47, 45, 42, 39, 35, 31, 27, 22, 17, 11,
    ];
    for core in 0..3 { assert_eq!((0..STEPS).map(|i| DEFAULTS.estimate(core, i)).collect::<Vec<_>>(), expected); }
    assert_eq!(DEFAULTS.estimate(0, 1000), 11);
}

#[test]
fn an_estimate_stays_in_its_range() {
    let low = PowerData { b0: [100; 3], ..DEFAULTS };
    assert_eq!(low.estimate(0, 63), -8);
    let steep = PowerData { a1: [-32768; 3], ..DEFAULTS };
    assert_eq!(steep.estimate(0, 63), -8);
    let high = PowerData { b0: [i16::MAX; 3], ..DEFAULTS };
    assert_eq!(high.estimate(0, 0), 127);
}

#[test]
fn the_cores_blocks_are_read_from_their_places() {
    let mut words = sprom(76);
    words[0x70] = 0x3E50;
    words[0x81] = 0xFE50;
    let d = PowerData::from_words(&words).unwrap();
    assert_eq!(d, PowerData { max: [76, 80, 76], a1: [-424, -424, -432], ..DEFAULTS });
}

#[test]
fn words_that_are_no_power_data_are_refused() {
    assert_eq!(PowerData::from_words(&[0xFFFF; 220]), None);
    assert_eq!(PowerData::from_words(&[0; 220]), None);
    assert_eq!(PowerData::from_words(&sprom(76)[..0x82]), None);
    for max in [0, 39, 93, 255] { assert_eq!(PowerData::from_words(&sprom(max)), None, "{max}"); }
    for (at, wrong) in [(0x61, 424), (0x72, 0xEA14), (0x83, 1393)] {
        let mut words = sprom(76);
        words[at] = wrong;
        assert_eq!(PowerData::from_words(&words), None, "word {at:#x}");
    }
}

#[test]
fn the_power_asked_for_keeps_to_the_sprom_and_the_country() {
    // 19 dBm less 1 dB for the highest rates and 1.5 dB of margin; three quarters of that with no country known.
    assert_eq!((DEFAULTS.target(None, false), DEFAULTS.target(None, true)), (66, 61));
    // 20 dBm for the three cores together, 15.25 each; the world's rule asks no less than that.
    assert_eq!((DEFAULTS.target(Some(20), false), DEFAULTS.target(Some(20), true)), (61, 61));
    assert_eq!((DEFAULTS.target(Some(14), false), DEFAULTS.target(Some(14), true)), (37, 37));
    // A generous country leaves the SPROM's limit, a strict one never less than 2 dBm.
    assert_eq!((DEFAULTS.target(Some(30), false), DEFAULTS.target(Some(30), true)), (66, 61));
    assert_eq!(DEFAULTS.target(Some(0), false), 8);
    // The weakest core counts.
    assert_eq!(PowerData { max: [76, 76, 60], ..DEFAULTS }.target(None, false), 50);
}

// What the MacBook Pro's cores sent at a gain entry on 2026-12-31, in quarter dBm: measured at 46, 40, 34, 28 and 25, the
// rest between them.
fn sent(core: usize, entry: u16) -> i8 {
    const AT: [u16; 5] = [46, 40, 34, 28, 25];
    const POWER: [[i32; 5]; 3] = [[23, 35, 44, 59, 63], [22, 36, 46, 63, 67], [14, 27, 35, 50, 55]];
    let e = entry.clamp(25, 46);
    let k = (0..4).find(|&k| e <= AT[k] && e >= AT[k + 1]).unwrap();
    let (from, to) = (POWER[core][k], POWER[core][k + 1]);
    (from + (to - from) * (AT[k] - e) as i32 / (AT[k] - AT[k + 1]) as i32) as i8
}

#[test]
fn each_core_comes_to_the_power_asked_for_and_stays() {
    for target in [30u8, 35, 43, 50, 61, 66] {
        for core in 0..3 {
            let mut hold = Hold::new();
            let mut moves = 0;
            for _ in 0..30 { if hold.look(Some(sent(core, hold.entry)), target) { moves += 1; } }
            let now = sent(core, hold.entry);
            assert!(hold.settled(Some(now), target), "core {core}, {target} asked: {now} at {hold:?}");
            assert!(now as i32 - target as i32 <= 1 && moves <= 12, "core {core}, {target} asked: {now} after {moves} moves");
            let entry = hold.entry;
            for _ in 0..10 { assert!(!hold.look(Some(now), target)); }
            assert_eq!(hold.entry, entry);
        }
    }
}

#[test]
fn two_entries_around_the_power_asked_for_do_not_take_turns() {
    // Core 1 on the MacBook: 63 at entry 28, 56 at 29, 61 asked.
    let sent = |e: u16| if e <= 28 { 63 } else { 56 - (e as i8 - 29) * 2 };
    let mut hold = Hold::new();
    for _ in 0..30 { hold.look(Some(sent(hold.entry)), 61); }
    assert_eq!(hold.entry, 29);
    for _ in 0..50 { assert!(!hold.look(Some(sent(hold.entry)), 61) && hold.settled(Some(56), 61)); }
    // Warmer by 1 dB, it stays; with 2 dB missing, or another power asked for, the stronger entry is tried again.
    for _ in 0..5 { assert!(!hold.look(Some(54), 61)); }
    let mut cooler = hold;
    cooler.look(Some(52), 61); cooler.look(Some(52), 61);
    assert!(cooler.entry < 29, "{cooler:?}");
    assert!(!hold.asked(66));
    for _ in 0..6 { hold.look(Some(sent(hold.entry)), 66); }
    assert!(hold.entry <= 28, "{hold:?}");
}

#[test]
fn a_lower_limit_is_kept_to_at_once() {
    for core in 0..3 {
        let mut hold = Hold::new();
        for _ in 0..20 { hold.look(Some(sent(core, hold.entry)), 61); }
        // A country that allows less: no frame waits for the next look at 6 dB too much.
        assert!(hold.asked(37));
        assert!((sent(core, hold.entry) as i32) <= 37 + 4, "core {core}: {} at {hold:?}", sent(core, hold.entry));
        for _ in 0..20 { hold.look(Some(sent(core, hold.entry)), 37); }
        assert!(hold.settled(Some(sent(core, hold.entry)), 37));
        // More is allowed again: the entry waits for the detectors.
        let entry = hold.entry;
        assert!(!hold.asked(61) && hold.entry == entry);
    }
    // Before anything was sent, the start's power counts; asked again for the same, nothing moves.
    let mut fresh = Hold::new();
    assert!(!fresh.asked(66) && fresh.asked(13) && fresh.entry == 52);
    assert!(!fresh.asked(13) && fresh.asked(0) && fresh.entry == 59);
    for _ in 0..60 { fresh.look(Some(100), 0); }
    assert!(fresh.entry == 80 && !fresh.asked(0));
}

#[test]
fn a_reading_gone_wrong_moves_nothing() {
    let mut hold = Hold::new();
    for _ in 0..20 { hold.look(Some(sent(0, hold.entry)), 61); }
    let entry = hold.entry;
    // As the PHY's own control saw them: one reading far too low between good ones, or none.
    for wrong in [Some(-3), None, Some(-128), Some(127)] {
        for _ in 0..3 { hold.look(Some(sent(0, entry)), 61); hold.look(wrong, 61); }
        assert_eq!(hold.entry, entry, "{wrong:?}");
    }
}

#[test]
fn the_gain_stays_between_its_ends() {
    // A detector that never answers more than nothing: the strongest entry, no further; one stuck high: the weakest.
    let mut hold = Hold::new();
    for _ in 0..100 { hold.look(Some(-8), 66); }
    assert_eq!(hold.entry, STRONGEST);
    assert!(hold.settled(Some(-8), 66));
    for _ in 0..200 { hold.look(Some(100), 66); }
    assert_eq!(hold.entry, 80);
    assert!(!hold.settled(Some(100), 66) && !hold.settled(None, 66));
    assert_eq!(Hold::new().entry, START);
}

#[test]
fn an_antennas_gain_is_whole_and_quarter_db() {
    for (word, gain) in [(0x0000u16, 0i8), (0x0005, 20), (0x0086, 26), (0x00FF, 8), (0x003E, -8), (0x007E, -7)] {
        let mut words = sprom(76);
        words[0x4F] = word;
        assert_eq!(PowerData::from_words(&words).unwrap().antenna[0], gain, "{word:#x}");
    }
}

#[test]
fn a_reading_is_six_signed_bits() {
    assert_eq!([0x0000, 0x001F, 0x0020, 0x003F, 0x3F15].map(tssi), [0, 31, -32, -1, 21]);
}
