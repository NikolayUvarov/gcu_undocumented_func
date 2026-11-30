//! sunxi_mmc's SDIO layer (100004-MOB-0015) against a model of the Allwinner controller with an SDIO card behind it
//! (tests/sdio_model.rs): the card's set-up from any state and the clocks of each step, its CCCR and CIS, four lines,
//! CMD52 and CMD53 in byte and block modes at incrementing and fixed addresses, a function's enable and block size, and
//! the failures: an empty slot, a card never ready, voltages refused, a CRC error (the function's transfer aborted), the
//! card's error flags. The model is written from the same specification as the driver: it says nothing of a board
//! (MC-12.1).
#![allow(dead_code)]
#[path = "../sunxi_mmc/src/host.rs"]
mod host;
#[path = "../sunxi_mmc/src/sdio.rs"]
mod sdio;
#[path = "sdio_model.rs"]
mod model;

use host::*;
use model::*;

/// Clocks of the model's 24 MHz for most tests: 184 kHz to identify, then 12 MHz (bcm_fmac times its own, sdio::card_clock).
const CLOCKS: sdio::Clocks = sdio::Clocks { ident: 65, data: 1 };

/// A function of 64 KiB of memory, its registers its bytes; at a fixed address a FIFO of what was written there.
struct Memory { bytes: Vec<u8>, fifo: Vec<u8>, ready_after: u32, polls: u32 }
impl Memory { fn new() -> Self { Memory { bytes: (0..65536u32).map(|i| (i * 13 + 7) as u8).collect(), fifo: Vec::new(), ready_after: 0, polls: 0 } } }
impl Function for Memory {
    fn read(&mut self, address: u32) -> u8 { self.bytes[address as usize & 0xFFFF] }
    fn write(&mut self, address: u32, value: u8) { self.bytes[address as usize & 0xFFFF] = value; }
    fn write_bytes(&mut self, address: u32, incrementing: bool, data: &[u8]) {
        if incrementing { self.bytes[address as usize..address as usize + data.len()].copy_from_slice(data) } else { self.fifo.extend_from_slice(data) }
    }
    fn ready(&mut self) -> bool { self.polls += 1; self.polls > self.ready_after }
}

fn card() -> Card { Card::new(0x02D0, 0xA9A6, vec![Box::new(Memory::new()), Box::new(Memory::new())]) }

fn ready(faults: Faults) -> (TestHost, sdio::Card) {
    let mut host = host(card(), faults);
    let card = sdio::init(&mut host, CLOCKS, true).expect("the card set up");
    (host, card)
}

fn indices(seen: &[Seen]) -> Vec<u8> { seen.iter().map(|s| s.index).collect() }

#[test]
fn a_card_is_set_up_from_its_power_on() {
    let (host, card) = ready(Faults::default());
    let seen = &host.bus.seen;
    // The reset (not answered before CMD5), CMD0, CMD5 to probe and three times until ready, CMD3, CMD7, then CMD52s.
    assert_eq!(indices(seen)[..9], [52, 0, 5, 5, 5, 5, 3, 7, 52]);
    assert_eq!(seen[0].arg, sdio::direct(true, 0, false, sdio::IO_ABORT, sdio::RESET));
    assert_ne!(seen[1].flags & INIT_SEQUENCE, 0, "CMD0 sends the 80 clocks first");
    assert_eq!((seen[2].arg, seen[3].arg), (0, sdio::OCR_VOLTAGES));
    assert_eq!(seen[7].arg, (RCA as u32) << 16);
    // Identified at 400 kHz or less (24 MHz / 130), then 12 MHz on four lines.
    assert!(seen[..8].iter().all(|s| s.hz <= 400_000 && s.hz >= 100_000 && s.width == 0), "{:?}", &seen[..8]);
    assert_eq!((host.bus.hz(), host.bus.width), (12_000_000, 1));
    assert!(host.bus.card.four());
    assert_eq!(card, sdio::Card { rca: RCA, ocr: 1 << 31 | 2 << 28 | 0x00FF_8000, functions: 2, memory: false, revision: 0x43, capability: 0x13,
        vendor: 0x02D0, device: 0xA9A6, block_max: 512, speed: 0x32, four_bit: true });
    // No DMA, no interrupt, the FIFO the CPU's.
    assert_eq!((host.bus.dmac, host.bus.imask, host.bus.tmout), (0, 0, 0xFFFF_FFFF));
}

#[test]
fn a_card_already_set_up_is_reset_first() {
    let (mut host, _) = ready(Faults::default());
    let before = host.bus.card.resets;
    let card = sdio::init(&mut host, CLOCKS, true).expect("set up again");
    assert_eq!(host.bus.card.resets, before + 1, "RES reset the card's I/O");
    assert_eq!(card.rca, RCA);
}

#[test]
fn one_line_where_asked_or_where_a_low_speed_card_has_no_four() {
    let mut host = host(card(), Faults::default());
    let card = sdio::init(&mut host, CLOCKS, false).unwrap();
    assert!(!card.four_bit && !host.bus.card.four() && host.bus.width == 0);
    let mut host = model::host(model::Card::new(0x02D0, 0xA9A6, vec![Box::new(Memory::new())]), Faults { low_speed: true, ..Faults::default() });
    let card = sdio::init(&mut host, CLOCKS, true).unwrap();
    assert!(!card.four_bit && host.bus.width == 0);
    // Data on the one line still goes.
    let mut out = [0u8; 16];
    sdio::read(&mut host, 1, 0, true, 64, &mut out).unwrap();
}

#[test]
fn an_rca_of_zero_is_asked_again() {
    let (host, card) = ready(Faults { zero_rca_first: true, ..Faults::default() });
    assert_eq!(card.rca, RCA);
    assert_eq!(indices(&host.bus.seen)[6..9], [3, 3, 7]);
}

#[test]
fn bytes_go_through_cmd52() {
    let (mut host, _) = ready(Faults::default());
    sdio::write_byte(&mut host, 1, 0x1000E, 0x28).unwrap();
    assert_eq!(sdio::read_byte(&mut host, 1, 0x1000E).unwrap(), 0x28);
    let last = host.bus.seen.last().unwrap();
    assert_eq!(last.arg, sdio::direct(false, 1, false, 0x1000E, 0));
    // A function the card does not have: R5's function number flag.
    match sdio::read_byte(&mut host, 5, 0) {
        Err(fault) => assert_eq!((fault.what, fault.index, fault.response & 0x0200), (What::Status, 52, 0x0200)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn cmd53_moves_blocks_then_bytes_at_an_incrementing_address() {
    let (mut host, _) = ready(Faults::default());
    sdio::set_block_size(&mut host, 1, 64).unwrap();
    assert_eq!(host.bus.card.block_size(1), 64);
    let data: Vec<u8> = (0..1000u32).map(|i| (i * 31) as u8).collect();
    sdio::write(&mut host, 1, 0x200, true, 64, &data).unwrap();
    let writes: Vec<Seen> = host.bus.seen.iter().filter(|s| s.index == 53).copied().collect();
    // 15 blocks of 64 bytes at 0x200, then 40 bytes at 0x5C0.
    assert_eq!(writes.len(), 2);
    assert_eq!((writes[0].arg, writes[0].blksz, writes[0].bytcnt), (sdio::extended(true, 1, true, true, 0x200, 15), 64, 960));
    assert_eq!((writes[1].arg, writes[1].blksz, writes[1].bytcnt), (sdio::extended(true, 1, false, true, 0x5C0, 40), 40, 40));
    let mut out = vec![0u8; 1000];
    sdio::read(&mut host, 1, 0x200, true, 64, &mut out).unwrap();
    assert_eq!(out, data);
    assert_eq!(host.bus.fifo_writes_while_full, 0);
    // More than 511 blocks take a second command.
    let mut big = vec![0u8; 600 * 64];
    sdio::read(&mut host, 1, 0, true, 64, &mut big).unwrap();
    let reads: Vec<u32> = host.bus.seen.iter().rev().take(2).map(|s| s.arg).collect();
    assert_eq!(reads, [sdio::extended(false, 1, true, true, 511 * 64, 89), sdio::extended(false, 1, true, true, 0, 511)]);
    // 512 bytes in byte mode are coded as a count of 0.
    sdio::set_block_size(&mut host, 2, 512).unwrap();
    let mut one = vec![0u8; 512];
    sdio::read(&mut host, 2, 0, true, 512, &mut one).unwrap();
    assert_eq!(host.bus.seen.last().unwrap().arg, sdio::extended(false, 2, true, true, 0, 1));
    sdio::read(&mut host, 2, 0, true, 512, &mut one[..508]).unwrap();
    assert_eq!(host.bus.seen.last().unwrap().arg, sdio::extended(false, 2, false, true, 0, 508));
}

#[test]
fn cmd53_at_a_fixed_address_feeds_a_fifo() {
    let (mut host, _) = ready(Faults::default());
    sdio::set_block_size(&mut host, 2, 512).unwrap();
    let frame: Vec<u8> = (0..1100u32).map(|i| i as u8).collect();
    sdio::write(&mut host, 2, 0x8000, false, 512, &frame).unwrap();
    let args: Vec<u32> = host.bus.seen.iter().rev().take(2).map(|s| s.arg).collect();
    assert_eq!(args, [sdio::extended(true, 2, false, false, 0x8000, 76), sdio::extended(true, 2, true, false, 0x8000, 2)]);
}

#[test]
fn a_length_of_no_whole_word_is_refused_before_the_card() {
    let (mut host, _) = ready(Faults::default());
    let before = host.bus.seen.len();
    assert_eq!(sdio::read(&mut host, 1, 0, true, 64, &mut [0u8; 6]), Err(sdio::Error::Length(6)));
    assert_eq!(sdio::write(&mut host, 1, 0, true, 1024, &[0u8; 8]), Err(sdio::Error::Length(8)));
    assert_eq!(host.bus.seen.len(), before);
}

#[test]
fn a_function_is_enabled_and_awaited() {
    let mut memory = Memory::new();
    memory.ready_after = 5;
    let mut host = host(model::Card::new(0x02D0, 0xA9A6, vec![Box::new(Memory::new()), Box::new(memory)]), Faults::default());
    sdio::init(&mut host, CLOCKS, true).unwrap();
    sdio::enable(&mut host, 1, 100_000_000).unwrap();
    let start = host.clock.now;
    sdio::enable(&mut host, 2, 1_000_000_000).unwrap();
    assert_eq!(host.bus.card.cccr[0x02], 0x06);
    assert!(host.clock.now - start >= 4 * sdio::RETRY_NS, "waited between its polls");
    sdio::disable(&mut host, 2).unwrap();
    assert_eq!(host.bus.card.cccr[0x02], 0x02);
}

#[test]
fn a_function_never_ready_fails_at_its_deadline() {
    let mut memory = Memory::new();
    memory.ready_after = u32::MAX;
    let mut host = host(model::Card::new(0x02D0, 0xA9A6, vec![Box::new(memory)]), Faults::default());
    sdio::init(&mut host, CLOCKS, true).unwrap();
    let start = host.clock.now;
    assert_eq!(sdio::enable(&mut host, 1, 300_000_000), Err(sdio::Error::NotReady(1)));
    let took = host.clock.now - start;
    assert!(took >= 300_000_000 && took < 300_000_000 + 2 * sdio::RETRY_NS, "{took} ns");
}

#[test]
fn a_crc_error_aborts_the_functions_transfer() {
    let (mut host, _) = ready(Faults::default());
    sdio::set_block_size(&mut host, 1, 64).unwrap();
    host.bus.faults.crc_on = Some(1);
    match sdio::read(&mut host, 1, 0, true, 64, &mut [0u8; 256]) {
        Err(sdio::Error::Fault(fault)) => { assert_eq!((fault.what, fault.index), (What::Errors, 53)); assert_ne!(fault.rint & DATA_CRC, 0); }
        other => panic!("{other:?}"),
    }
    assert_eq!(host.bus.card.aborts, [1]);
    // The controller recovered: the next transfer goes.
    host.bus.faults.crc_on = None;
    sdio::read(&mut host, 1, 0, true, 64, &mut [0u8; 256]).unwrap();
}

#[test]
fn the_cards_error_flags_fail_a_transfer() {
    let (mut host, _) = ready(Faults::default());
    host.bus.faults.r5_extra = 0x0100; // OUT_OF_RANGE
    match sdio::read(&mut host, 1, 0, true, 64, &mut [0u8; 8]) {
        Err(sdio::Error::Fault(fault)) => assert_eq!((fault.what, fault.index, fault.response & sdio::R5_ERRORS), (What::Status, 53, 0x0100)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_empty_slot_fails_at_once() {
    let mut host = host(card(), Faults { no_card: true, ..Faults::default() });
    match sdio::init(&mut host, CLOCKS, true) {
        Err(sdio::Failure::Fault(sdio::Step::Probe, fault)) => assert!(fault.no_answer() && fault.index == 5),
        other => panic!("{other:?}"),
    }
    assert!(host.clock.now < 100_000_000, "{} ns", host.clock.now);
}

#[test]
fn a_card_never_ready_fails_at_the_deadline() {
    let mut host = host(card(), Faults { never_ready: true, ..Faults::default() });
    let start = host.clock.now;
    assert!(matches!(sdio::init(&mut host, CLOCKS, true), Err(sdio::Failure::NotReady(ocr)) if ocr & sdio::R4_READY == 0));
    let took = host.clock.now - start;
    assert!(took >= sdio::READY_NS && took < sdio::READY_NS + 100_000_000, "{took} ns");
}

#[test]
fn a_card_without_the_boards_voltages_is_refused() {
    let mut host = host(card(), Faults { ocr: Some(0x0000_0080), ..Faults::default() }); // 1.8 V alone
    assert_eq!(sdio::init(&mut host, CLOCKS, true), Err(sdio::Failure::Voltage(2 << 28 | 0x80)));
    assert_eq!(indices(&host.bus.seen), [52, 0, 5], "no CMD5 with voltages it does not have");
}

#[test]
fn a_cis_is_walked_to_its_end_and_no_further() {
    let (mut host, _) = ready(Faults::default());
    let mut codes = Vec::new();
    sdio::cis(&mut host, CIS_AT, |code, body| codes.push((code, body.len()))).unwrap();
    assert_eq!(codes, [(0x80, 2), (0x20, 4), (0x22, 4)], "the null tuple skipped, the end tuple ends it");
    // A CIS that never ends stops at its tuples' limit; a pointer outside the CIS area reads nothing.
    host.bus.card.cis = [0x10, 0x00].repeat(200);
    let mut count = 0;
    sdio::cis(&mut host, CIS_AT, |_, _| count += 1).unwrap();
    assert_eq!(count, 64);
    let before = host.bus.seen.len();
    sdio::cis(&mut host, 0x20000, |_, _| panic!("no tuple")).unwrap();
    assert_eq!(host.bus.seen.len(), before);
}

#[test]
fn the_arguments_of_cmd52_and_cmd53() {
    assert_eq!(sdio::direct(true, 1, true, 0x1000E, 0x28), 0x9A00_1C28);
    assert_eq!(sdio::direct(false, 0, false, 0x06, 0), 0x0000_0C00);
    assert_eq!(sdio::extended(false, 2, true, true, 0x8000, 3), 0x2D00_0003);
    assert_eq!(sdio::extended(true, 1, false, true, 0x18000, 512), 0x9700_0000);
}

#[test]
fn a_write_just_after_the_fifos_reset_at_a_slow_module_clock_loses_no_word() {
    // mmc1 on the board: the FIFO's reset ends inside after its bit reads clear, dropping what is written meanwhile.
    let mut host = host(card(), Faults { base_hz: Some(MMC1_HZ), fifo_lag: 16, ..Faults::default() });
    sdio::init(&mut host, sdio::Clocks { ident: 0, data: 0 }, true).unwrap();
    sdio::set_block_size(&mut host, 1, 64).unwrap();
    // bcm_fmac's first write, a backplane word in byte mode; then blocks and bytes.
    sdio::write(&mut host, 1, 0x8600, true, 64, &0x0177_4181u32.to_le_bytes()).expect("a word written");
    let data: Vec<u8> = (0..1000u32).map(|i| (i * 7 + 1) as u8).collect();
    sdio::write(&mut host, 1, 0x200, true, 64, &data).expect("blocks then bytes written");
    assert!(host.bus.fifo_dropped > 0, "the FIFO dropped the first tries");
    let mut word = [0u8; 4];
    sdio::read(&mut host, 1, 0x8600, true, 64, &mut word).unwrap();
    assert_eq!(u32::from_le_bytes(word), 0x0177_4181);
    let mut out = vec![0u8; 1000];
    sdio::read(&mut host, 1, 0x200, true, 64, &mut out).unwrap();
    assert_eq!(out, data);
}

#[test]
fn a_card_that_does_not_answer_just_after_res_is_asked_again() {
    // The AP6212 at 200 kHz leaves the first CMD5 after RES unanswered (the board, 100004-MOB-0015).
    let (mut host, _) = ready(Faults::default());
    host.bus.card.deaf_after_reset = 1;
    let from = host.bus.seen.len();
    let card = sdio::init(&mut host, CLOCKS, true).expect("set up again");
    assert_eq!(card.rca, RCA);
    let again = &host.bus.seen[from..];
    assert_eq!(indices(again)[..4], [52, 0, 5, 5]);
    assert_eq!((again[2].arg, again[3].arg, again[4].arg), (0, 0, sdio::OCR_VOLTAGES), "the probe asked again, then the voltages");
    // A card that keeps silent fails at the probe within PROBE_NS.
    host.bus.card.deaf_after_reset = u32::MAX;
    let start = host.clock.now;
    match sdio::init(&mut host, CLOCKS, true) {
        Err(sdio::Failure::Fault(sdio::Step::Probe, fault)) => assert!(fault.no_answer()),
        other => panic!("{other:?}"),
    }
    let took = host.clock.now - start;
    assert!(took >= sdio::PROBE_NS && took < sdio::PROBE_NS + 3 * sdio::RETRY_NS, "{took} ns");
}

#[test]
fn the_card_clock_is_timed_whatever_u_boot_left() {
    // mmc1 as the board has it, U-Boot's probe's 24 MHz, a card's high speed: identified at 400 kHz or less, then 25 MHz or less.
    for (base, ident, data) in [(MMC1_HZ, 0, 0), (BASE_HZ, 38, 1), (52_000_000, 82, 2)] {
        let mut host = host(card(), Faults { base_hz: Some(base), ..Faults::default() });
        let hz = sdio::card_clock(&mut host).unwrap();
        assert!(hz.abs_diff(base) * 100 <= base, "{hz} Hz timed of {base}");
        let zeros: Vec<u32> = host.bus.seen.iter().filter(|s| s.index == 0).map(|s| s.flags & INIT_SEQUENCE).collect();
        assert!(zeros.len() >= 2 * sdio::TIMINGS && zeros.iter().filter(|&&f| f != 0).count() * 2 == zeros.len(), "CMD0 with the 80 clocks and without");
        let clocks = sdio::clocks(hz);
        assert_eq!((clocks.ident, clocks.data), (ident, data), "of {base}");
        let from = host.bus.seen.len();
        sdio::init(&mut host, clocks, true).unwrap();
        let seen = &host.bus.seen[from..];
        let select = seen.iter().position(|s| s.index == 7).unwrap();
        assert!(seen[..=select].iter().all(|s| s.hz <= sdio::IDENT_HZ), "identified at {:?}", seen.iter().map(|s| s.hz).collect::<Vec<_>>());
        assert!(host.bus.hz() <= sdio::DATA_HZ && host.bus.hz() * 4 > sdio::DATA_HZ.min(base), "data at {} Hz of {base}", host.bus.hz());
    }
    assert_eq!(sdio::clocks(320_000), sdio::Clocks { ident: 0, data: 0 });
    assert_eq!(sdio::clocks(330_000), sdio::Clocks { ident: 1, data: 0 }, "a quarter's margin over the timing");
}
