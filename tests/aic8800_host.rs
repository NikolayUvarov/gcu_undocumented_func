// Model of the two A733 SDIO functions. No firmware, power transitions or radio transmissions.
#![allow(dead_code)]
#[path = "../sunxi_mmc/src/host.rs"] mod host;
#[path = "../sunxi_mmc/src/sdio.rs"] mod sdio;
#[path = "sdio_model.rs"] mod model;
#[path = "../aic8800/src/identify.rs"] mod identify;
#[path = "../aic8800/src/discover.rs"] mod discover;

use identify::{probe, Error, D80};
use discover::{discover, Error as Start, Rails, Setup};
struct Unopened;
impl model::Function for Unopened {
    fn read(&mut self, _: u32) -> u8 { panic!("function accessed before identification") }
    fn write(&mut self, _: u32, _: u8) { panic!("function modified before identification") }
}
fn d80_card() -> model::Card {
    let mut card = model::Card::new(0, 0, vec![Box::new(Unopened), Box::new(Unopened)]);
    for n in 1..=2 {
        let at = model::CIS_AT + card.cis.len() as u32;
        card.fbr[n][0] = 7;
        card.fbr[n][9..12].copy_from_slice(&at.to_le_bytes()[..3]);
        card.cis.extend_from_slice(&[0x00, 0x81, 1, 0x05, 0x20, 4, 0xa1, 0xc8, 0x82, (n - 1) as u8, 0xff]);
    }
    card
}
fn selected() -> (model::TestHost, sdio::Card) {
    let mut host = model::host(d80_card(), model::Faults::default());
    let card = sdio::init(&mut host, sdio::Clocks { ident: 65, data: 1 }, true).unwrap();
    host.bus.seen.clear();
    (host, card)
}
#[test]
fn two_independent_manufacturer_tuples_by_cmd52_read_only() {
    let (mut host, card) = selected();
    assert_eq!(probe(&mut host, &card), Ok(D80 { wlan: 1, bsp: 2 }));
    assert_eq!(host.bus.card.cccr[2], 0);
    assert!(host.bus.seen.iter().all(|cmd| cmd.index == 52 && cmd.arg >> 28 == 0));
}
#[test]
fn no_combination_card_wrong_function_or_shared_identity() {
    let (mut host, card) = selected();
    for bad in [sdio::Card { memory: true, ..card }, sdio::Card { functions: 1, ..card }, sdio::Card { rca: 0, ..card }] {
        assert_eq!(probe(&mut host, &bad), Err(Error::Topology));
    }
    assert!(host.bus.seen.is_empty());
    let first = host.bus.card.fbr[1];
    host.bus.card.fbr[2] = first;
    assert_eq!(probe(&mut host, &card), Err(Error::Identity));
    host.bus.card.fbr[1][0] = 0x0f;
    assert_eq!(probe(&mut host, &card), Err(Error::Class));
}
#[test]
fn malformed_cis_stops_before_out_of_range_or_bulk_io() {
    for addr in [0, sdio::CIS_START - 1, sdio::CIS_END + 1, 0xffffff] {
        let (mut host, card) = selected();
        host.bus.card.fbr[1][9..12].copy_from_slice(&addr.to_le_bytes()[..3]);
        assert_eq!(probe(&mut host, &card), Err(Error::Pointer));
        assert_eq!(host.bus.seen.len(), 4);
    }
    for malformed in [&[0x20, 3, 1, 2, 3, 0xff][..], &[0x20,4,1,2,3,4,0x20,4,1,2,3,4,0xff], &[0; 65]] {
        let (mut host, card) = selected();
        let start = host.bus.card.cis.len() - 22;
        host.bus.card.cis.truncate(start);
        host.bus.card.cis.extend_from_slice(malformed);
        assert_eq!(probe(&mut host, &card), Err(Error::Tuple));
        assert!(host.bus.seen.len() <= 68);
    }
    let (mut host, card) = selected();
    host.bus.faults.stuck = Some(52);
    assert!(matches!(probe(&mut host, &card), Err(Error::Bus(_))));
}

const SETUP: Setup = Setup {
    base: 0x0402_1000, length: 4096, pg0_to_pg5_sdc1: true, rails: Rails::Read { bldo5_uv: 1_800_000, cldo1_uv: 1_800_000 },
    wlan_ready: true, exclusive_reset: true, card_base_hz: 12_000_000,
};

struct Sdc1 {
    model: model::Model,
    inject: Option<(usize, u32)>,
    reads: usize,
    writes: usize,
}
impl host::Bus for Sdc1 {
    fn read(&mut self, offset: usize) -> u32 {
        self.reads += 1;
        if let Some((at, value)) = self.inject {
            if offset == at { return value; }
        }
        if offset == host::VERSION { host::V5P3X_VERSION } else { self.model.read(offset) }
    }
    fn write(&mut self, offset: usize, value: u32) {
        self.writes += 1;
        self.model.write(offset, value);
    }
}
fn port(faults: model::Faults) -> (Sdc1, model::TestClock) {
    let faults = model::Faults { base_hz: faults.base_hz.or(Some(SETUP.card_base_hz)), ..faults };
    let model = model::Model::new(d80_card(), faults);
    let clock = model::TestClock { card: model.elapsed.clone(), ..Default::default() };
    (Sdc1 { model, inject: None, reads: 0, writes: 0 }, clock)
}

#[test]
fn no_controller_access_before_radio_and_shared_reset_ownership() {
    let (mut s, mut t) = port(Default::default());
    for (setup, error) in [
        (Setup { base: 0x0402_0000, ..SETUP }, Start::Wiring),
        (Setup { base: 0x0402_2000, ..SETUP }, Start::Wiring),
        (Setup { length: host::SPAN, ..SETUP }, Start::Wiring),
        (Setup { length: 8192, ..SETUP }, Start::Wiring),
        (Setup { pg0_to_pg5_sdc1: false, ..SETUP }, Start::Wiring),
        (Setup { wlan_ready: false, ..SETUP }, Start::Power),
        (Setup { rails: Rails::Read { bldo5_uv: 3_300_000, cldo1_uv: 1_800_000 }, ..SETUP }, Start::Power),
        (Setup { rails: Rails::Read { bldo5_uv: 1_800_000, cldo1_uv: 0 }, ..SETUP }, Start::Power),
        (Setup { exclusive_reset: false, ..SETUP }, Start::Shared),
    ] {
        assert_eq!(discover(&mut s, &mut t, setup), Err(error));
    }
    for card_base_hz in [0, 399_999, 204_000_001, 400_000_000, u64::MAX] {
        assert_eq!(discover(&mut s, &mut t, Setup { card_base_hz, ..SETUP }), Err(Start::Clock));
    }
    assert_eq!((s.reads, s.writes), (0, 0));
}

#[test]
fn no_reset_or_command_when_the_host_is_busy_or_unrecognized() {
    for register in [
        (host::VERSION, !0), (host::GCTRL, host::DMA_ENABLE), (host::IMASK, host::CARD_INTERRUPT | 1),
        (host::IMASK, 1), (host::IDIE, 1),
        (host::GCTRL, host::DDR), (host::GCTRL, host::SOFT_RESET), (host::DMAC, 1 << 7),
        (host::DMAC, 1), (host::CMD, host::START), (host::STATUS, host::CARD_BUSY | host::FIFO_EMPTY),
        (host::STATUS, 0),
    ] {
        // A transfer cut short is another driver's while the FIFO is not the CPU's; the rest is refused either way.
        let transfer = register.0 == host::CMD || register.0 == host::STATUS;
        for by_cpu in if transfer { &[false][..] } else { &[false, true] } {
            let (mut s, mut t) = port(Default::default());
            host::Bus::write(&mut s.model, host::GCTRL, if *by_cpu { host::BY_CPU } else { 0 });
            s.inject = Some(if register.0 == host::GCTRL && *by_cpu { (host::GCTRL, register.1 | host::BY_CPU) } else { register });
            let found = discover(&mut s, &mut t, SETUP);
            if register.0 == host::VERSION { assert_eq!(found, Err(Start::Controller(!0))); } else { assert!(matches!(found, Err(Start::Active(_))), "{found:?}"); }
            assert_eq!(s.writes, 0);
        }
    }
}

// Function 1 once its firmware runs: its receive FIFO has something at every read.
struct Running;
impl model::Function for Running {
    fn read(&mut self, address: u32) -> u8 { assert_eq!(address, 0x0F); 0x5A }
    fn write(&mut self, _: u32, _: u8) { panic!("nothing is written here") }
}

#[test]
fn a_driver_stopped_in_the_middle_of_a_transfer_is_followed_by_one_that_starts() {
    use host::Bus;
    // What the A733 was left with on 2027-01-01 when the driver was killed in a read: the FIFO full, the CPU's, and no DMA.
    const LEFT: [u32; 5] = [0xa000_0110, 0, 0, 0x2375, 0x0801_ad09];
    for stopped in ["in a read", "before a write's command", "with its command not taken"] {
        let (mut s, mut t) = port(Default::default());
        assert_eq!(discover(&mut s, &mut t, SETUP), Ok(D80 { wlan: 1, bsp: 2 }));
        let before = s.model.card.resets;
        s.model.write(host::GCTRL, host::BY_CPU | host::INT_ENABLE);
        s.model.write(host::IMASK, host::CARD_INTERRUPT);
        match stopped {
            "in a read" => {
                s.model.card.functions[1] = Some(Box::new(Running));
                s.model.write(host::BLKSZ, 256);
                s.model.write(host::BYTCNT, 256);
                s.model.write(host::CARG, sdio::extended(false, 1, false, false, 0x0F, 256));
                s.model.write(host::CMD, host::START | host::RESPONSE | host::CHECK_CRC | host::DATA | host::WAIT_DATA | 53);
                s.model.read(host::STATUS);
            }
            "before a write's command" => s.model.write(host::FIFO, !0),
            _ => s.inject = Some((host::CMD, host::START | 52)),
        }
        let found = discover::found(&mut s).unwrap();
        assert!(found.stopped.is_some(), "{stopped}");
        assert_eq!(s.model.card.resets, before, "{stopped}: looked at, not touched");
        s.inject = None;
        // The next start: the controller and the card are reset, and the card is found as the first time.
        assert_eq!(discover(&mut s, &mut t, SETUP), Ok(D80 { wlan: 1, bsp: 2 }), "{stopped}");
        assert_eq!(s.model.card.resets, before + 1, "{stopped}");
        assert_eq!(s.model.imask, 0, "{stopped}");
        assert_eq!(discover::found(&mut s).unwrap().stopped, None, "{stopped}");
    }
    struct Board([u32; 5]);
    impl Bus for Board {
        fn read(&mut self, offset: usize) -> u32 {
            match offset { host::VERSION => discover::VERSIONS[1], host::GCTRL => self.0[0], host::IMASK => self.0[1], host::DMAC => self.0[2], host::CMD => self.0[3], host::STATUS => self.0[4], _ => 0 }
        }
        fn write(&mut self, _: usize, _: u32) { panic!("looked at, not touched") }
    }
    assert_eq!(discover::found(&mut Board(LEFT)), Ok(discover::Found { version: discover::VERSIONS[1], stopped: Some(LEFT) }));
    // The same with DMA on is never taken over: it may still write to memory.
    for (at, bits) in [(0, host::DMA_ENABLE), (2, 1 << 7), (2, 1)] {
        let mut words = LEFT;
        words[at] |= bits;
        assert_eq!(discover::found(&mut Board(words)), Err(Start::Active(words)));
    }
}

#[test]
fn the_cards_interrupt_alone_is_let_through_and_the_next_start_takes_it_back() {
    let (mut host, _) = selected();
    host.card_interrupt(true);
    assert_eq!(host.bus.imask, host::CARD_INTERRUPT);
    assert_ne!(host::Bus::read(&mut host.bus, host::GCTRL) & host::INT_ENABLE, 0);
    sdio::read_byte(&mut host, 0, 0).unwrap(); // a command beside it leaves it let through
    assert_eq!(host.bus.imask, host::CARD_INTERRUPT);
    host.card_interrupt(false);
    assert_eq!(host.bus.imask, 0);
    // A command that failed resets the controller, and the interrupt stays back until it is asked for again.
    host.card_interrupt(true);
    host.bus.faults.stuck = Some(52);
    sdio::read_byte(&mut host, 0, 0).unwrap_err();
    assert_eq!((host.bus.imask, host::Bus::read(&mut host.bus, host::GCTRL) & host::INT_ENABLE), (0, 0));
    // A driver stopped while it listened: its next start goes on, and begins with nothing let through.
    let (mut s, mut t) = port(Default::default());
    host::Bus::write(&mut s.model, host::GCTRL, host::BY_CPU | host::INT_ENABLE);
    s.model.imask = host::CARD_INTERRUPT;
    assert_eq!(discover(&mut s, &mut t, SETUP), Ok(D80 { wlan: 1, bsp: 2 }));
    assert_eq!((s.model.imask, host::Bus::read(&mut s.model, host::GCTRL) & host::INT_ENABLE), (0, 0));
}

#[test]
fn discovery_stays_on_one_line_and_at_identification_speed_through_both_cis_reads() {
    for (hz, expected) in [(400_000, 0), (400_001, 1), (800_001, 2), (12_000_000, 15),
                           (50_000_000, 63), (204_000_000, 255)] {
        let faults = model::Faults { base_hz: Some(hz), ocr: Some(0x0030_0000), ..Default::default() };
        let (mut s, mut t) = port(faults);
        assert_eq!(discover(&mut s, &mut t, Setup { card_base_hz: hz, ..SETUP }), Ok(D80 { wlan: 1, bsp: 2 }));
        assert_eq!(s.model.card.cccr[2], 0);
        assert_eq!((s.model.imask, s.model.dmac), (0, 0));
        let d = (s.model.latched & host::DIVIDER) as u64;
        assert_eq!(d, expected);
        let shared_hz = if d == 0 { hz } else { hz / (2 * d) };
        assert!((100_000..=400_000).contains(&shared_hz));
        assert!(s.model.seen.iter().all(|c| c.width == 0 && c.hz == shared_hz));
        let cmds = &s.model.seen;
        assert_eq!(cmds[0].arg, sdio::direct(true, 0, false, sdio::IO_ABORT, sdio::RESET));
        assert!(cmds[1..].iter().all(|c| matches!(c.index, 0 | 3 | 5 | 7) || c.index == 52 && c.arg >> 28 == 0));
        assert!(cmds.iter().any(|c| c.index == 5 && c.arg == 0x0030_0000));
    }
}

#[test]
fn failed_selection_has_a_deadline_and_never_enables_data_traffic() {
    for fault in [
        model::Faults { no_card: true, ..Default::default() },
        model::Faults { never_ready: true, ..Default::default() },
        model::Faults { ocr: Some(0x80), ..Default::default() },
    ] {
        let (mut s, mut t) = port(fault);
        assert!(matches!(discover(&mut s, &mut t, SETUP), Err(Start::Selection(_))));
        assert!(t.now < sdio::READY_NS + 100_000_000);
        assert!(s.model.seen.iter().all(|c| matches!(c.index, 0 | 5 | 52)));
        assert_eq!(s.model.card.cccr[2], 0);
    }
}

// 2026-12-16, window d21bbb077: SDC1 reads revision 0x04050530 (Linux, read-only), not the SD slot's 0x02050530; the
// first board run refused it. Both v5p3x revisions are taken; any other is refused with the value read.
#[test]
fn sdc1s_own_revision_is_taken_and_others_named() {
    for version in [0x0205_0530u32, 0x0405_0530] {
        let (mut s, mut t) = port(Default::default());
        s.inject = Some((host::VERSION, version));
        assert_ne!(discover(&mut s, &mut t, SETUP), Err(Start::Controller(version)));
    }
    let (mut s, mut t) = port(Default::default());
    s.inject = Some((host::VERSION, 0x0305_0530));
    assert_eq!(discover(&mut s, &mut t, SETUP), Err(Start::Controller(0x0305_0530)));
    assert_eq!(s.writes, 0);
}

// 205-DRV-0193: the bus after identification. The model hears a card over 25 MHz in high speed alone, with the fast phases alone.
fn raised(base_hz: u64, faults: model::Faults) -> (model::TestHost, Result<discover::Speed, host::Fault>) {
    let mut host = model::host(d80_card(), model::Faults { base_hz: Some(base_hz), ..faults });
    let ident = discover::divider(base_hz, sdio::IDENT_HZ).unwrap();
    let card = sdio::init(&mut host, sdio::Clocks { ident, data: ident }, false).unwrap();
    let speed = discover::raise(&mut host, &card, base_hz, sdio::HIGH_HZ);
    (host, speed)
}

#[test]
fn the_bus_runs_at_high_speed_where_the_card_answers_there() {
    let (mut host, speed) = raised(50_000_000, model::Faults::default());
    assert_eq!(speed, Ok(discover::Speed { four: true, hz: 50_000_000, high: true, fell_back: false }));
    assert_eq!((host.bus.hz(), host.bus.card.cccr[0x13], host.bus.drv_dl, host.bus.ntsr), (50_000_000, 0x03, 0x3_0000, 0x8000_0110));
    // The phases stay through the reset that follows a failed command.
    host.bus.faults.stuck = Some(52);
    sdio::read_byte(&mut host, 0, 0).unwrap_err();
    host.bus.faults.stuck = None;
    assert_eq!((host.bus.drv_dl, host.bus.ntsr), (0x3_0000, 0x8000_0110));
    assert_eq!(sdio::read_byte(&mut host, 0, 0), Ok(0x43));
}

#[test]
fn a_card_that_fails_at_high_speed_goes_back_to_25_mhz() {
    let (mut host, speed) = raised(50_000_000, model::Faults { slow_only: true, ..Default::default() });
    assert_eq!(speed, Ok(discover::Speed { four: true, hz: 25_000_000, high: false, fell_back: true }));
    assert_eq!((host.bus.hz(), host.bus.card.cccr[0x13], host.bus.drv_dl, host.bus.ntsr), (25_000_000, 0x01, 0x1_0000, 1 << 31));
    assert_eq!(sdio::read_byte(&mut host, 0, 0), Ok(0x43));
}

#[test]
fn no_high_speed_without_the_cards_word_or_a_faster_source() {
    // The mode not taken: 25 MHz, and nothing was tried faster.
    let (host, speed) = raised(50_000_000, model::Faults { no_high_speed: true, ..Default::default() });
    assert_eq!(speed, Ok(discover::Speed { four: true, hz: 25_000_000, high: false, fell_back: false }));
    assert!(host.bus.seen.iter().all(|c| c.hz <= 25_000_000));
    // The oscillator alone (PLL-PERI0 off): undivided, and the card's speed is not touched.
    let (host, speed) = raised(12_000_000, model::Faults::default());
    assert_eq!(speed, Ok(discover::Speed { four: true, hz: 12_000_000, high: false, fell_back: false }));
    assert_eq!((host.bus.card.cccr[0x13], host.bus.drv_dl), (0x01, 0x1_0000));
}

#[test]
fn a_card_started_again_without_high_speed_stays_at_25_mhz() {
    let (mut host, speed) = raised(50_000_000, model::Faults::default());
    assert!(speed.unwrap().high);
    // The firmware was not taken; the chip's enable pin has reset the whole card, its speed with it.
    host.bus.card = d80_card();
    host.phases(false);
    let card = sdio::init(&mut host, sdio::Clocks { ident: 63, data: 63 }, false).unwrap();
    let from = host.bus.seen.len();
    assert_eq!(discover::raise(&mut host, &card, 50_000_000, sdio::DATA_HZ), Ok(discover::Speed { four: true, hz: 25_000_000, high: false, fell_back: false }));
    assert_eq!((host.bus.hz(), host.bus.card.cccr[0x13], host.bus.drv_dl, host.bus.ntsr), (25_000_000, 0x01, 0x1_0000, 1 << 31));
    assert!(host.bus.seen[from..].iter().all(|c| c.hz <= 25_000_000));
}
