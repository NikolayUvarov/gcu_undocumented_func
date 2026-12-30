// 205-DRV-0156. The ES8389's start against a register model of the codec, with no hardware access.
#[path = "../common/es8389.rs"]
mod es8389;
use es8389::*;

/// Every register of the board's codec that does not read 0xFF, while Linux played 48 kHz (2026-12-30, regmap `7-0010`).
const BOARD: [(u8, u8); 89] = [
    (0x00, 0x01), (0x01, 0x08), (0x02, 0x00), (0x03, 0xC3), (0x04, 0x01), (0x05, 0x41), (0x06, 0x04), (0x07, 0xD0),
    (0x08, 0x10), (0x09, 0xD1), (0x0A, 0x80), (0x0B, 0x04), (0x0C, 0x01), (0x0D, 0x00), (0x0E, 0x00), (0x0F, 0x40),
    (0x10, 0xC4), (0x11, 0x00), (0x12, 0x01), (0x13, 0x01), (0x14, 0x01), (0x15, 0x01), (0x16, 0x35), (0x17, 0x09),
    (0x18, 0x91), (0x19, 0x28), (0x1A, 0x01), (0x1B, 0x01), (0x1C, 0x11), (0x20, 0x63), (0x21, 0x1F), (0x22, 0x7F),
    (0x23, 0x20), (0x24, 0x6A), (0x25, 0x04), (0x26, 0xBF), (0x27, 0xBF), (0x28, 0xBF), (0x29, 0x00), (0x2A, 0x00),
    (0x2B, 0x00), (0x2C, 0xC0), (0x2D, 0x00), (0x2E, 0x20), (0x2F, 0xC0), (0x30, 0xF4), (0x31, 0x00), (0x40, 0x60),
    (0x41, 0x7F), (0x42, 0x7F), (0x43, 0x10), (0x44, 0x00), (0x45, 0x03), (0x46, 0xBF), (0x47, 0xBF), (0x48, 0xBE),
    (0x49, 0x0F), (0x4A, 0x00), (0x4B, 0x00), (0x4C, 0xC0), (0x4D, 0x00), (0x60, 0xAA), (0x61, 0xF9), (0x62, 0x4F),
    (0x63, 0x06), (0x64, 0x8F), (0x65, 0x69), (0x66, 0x68), (0x67, 0xCD), (0x68, 0xCD), (0x69, 0x23), (0x6A, 0x05),
    (0x6B, 0x00), (0x6C, 0x00), (0x6D, 0x28), (0x6E, 0xAA), (0x6F, 0x66), (0x70, 0x99), (0x71, 0x44), (0x72, 0x1A),
    (0x73, 0x1A), (0xF0, 0x12), (0xF1, 0x0D), (0xF2, 0x7F), (0xF3, 0x3E), (0xF4, 0x00), (0xFD, 0x83), (0xFE, 0x89),
    (0xFF, 0x01),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event { Write(u8, u8), Wait(u32) }
use Event::*;

/// The codec: STATE reaches 13 only by a start of its analogue part with the clocks set, after `starts` of them.
struct Model { regs: [u8; 256], log: Vec<Event>, reads: Vec<u8>, starts: u32, stuck: Option<u8>, lost_after: Option<usize> }
impl Model {
    fn new() -> Model {
        let mut regs = [0xFF; 256];
        for (r, v) in CHIP_ID { regs[r as usize] = v; }
        Model { regs, log: Vec::new(), reads: Vec::new(), starts: 1, stuck: None, lost_after: None }
    }
    fn at(&self, r: u8) -> u8 { self.regs[r as usize] }
    fn place(&self, event: Event) -> usize { self.log.iter().rposition(|e| *e == event).unwrap_or_else(|| panic!("no {event:x?}")) }
}
impl Bus for Model {
    type Error = &'static str;
    fn read(&mut self, r: u8) -> Result<u8, Self::Error> {
        self.reads.push(r);
        // The bits that show the codec's own state, as the board reads them.
        Ok(match r { 0xF1 => if self.starts == 0 { 0x2D } else { 0x07 }, 0x10 | 0x60 | 0xF3 => 0x5A, 0x61 => self.at(r) | ANALOGUE_OWN, _ => self.at(r) })
    }
    fn write(&mut self, r: u8, v: u8) -> Result<(), Self::Error> {
        if self.lost_after == Some(self.log.len()) { return Err("no acknowledge"); }
        self.log.push(Write(r, v));
        if self.stuck != Some(r) { self.regs[r as usize] = v; }
        if (r, v) == (0x03, 0xC3) {
            assert_eq!((self.at(0x69), self.at(0x64), self.at(0x10), self.at(0x00), self.at(0x04)), (0x23, 0x8F, 0xE4, 0x01, 0x01), "a start in its order, after the clocks");
            self.starts = self.starts.saturating_sub(1);
        }
        Ok(())
    }
    fn wait_ms(&mut self, ms: u32) { self.log.push(Wait(ms)); }
}

#[test]
fn it_ends_with_the_registers_linux_played_with() {
    // What was last written: D9 by the first start, F9 by the second. The codec reads F9 after either.
    for (starts, again, analogue) in [(2, true, 0xF9), (1, false, 0xD9)] {
        let mut m = Model { starts, ..Model::new() };
        assert_eq!(start(&mut m), Ok(again));
        let written: Vec<u8> = m.log.iter().filter_map(|e| if let Write(r, _) = e { Some(*r) } else { None }).collect();
        for (r, v) in BOARD {
            if STATUS.contains(&r) || !written.contains(&r) { continue; }
            // Linux had the ADC's port muted while it only played.
            let expected = match r { ADC_PORT => 0x60, 0x61 => analogue, _ => v };
            assert_eq!(m.at(r), expected, "register {r:#04x}");
        }
        assert!(written.iter().all(|r| BOARD.iter().any(|b| b.0 == *r)), "no register Linux does not know");
        // Not written: what the reset leaves, as the board reads it.
        let left: Vec<u8> = BOARD.iter().map(|b| b.0).filter(|r| !written.contains(r)).collect();
        assert_eq!(left, [0x0E, 0x29, 0x2B, 0x2C, 0x2D, 0x2E, 0x4A, 0x4B, 0x65, 0x66, 0x67, 0x68, 0x6A, 0x6C, 0x71, 0xF2, 0xF4, 0xFD, 0xFE, 0xFF]);
    }
}

#[test]
fn the_ports_stay_muted_until_the_analogue_part_has_settled() {
    let mut m = Model::new();
    start(&mut m).unwrap();
    let (bias, settled) = (m.place(Write(0x24, 0x6A)), m.place(Wait(BIAS_MS)));
    assert_eq!(settled, bias + 1);
    assert_eq!(m.log[settled + 1..], [Write(0x4D, 0x00), Write(DAC_PORT, 0x60), Write(ADC_PORT, 0x60), Wait(STATE_MS)]);
    for port in [DAC_PORT, ADC_PORT] { assert!(m.place(Write(port, 0x63)) < m.place(Write(0x69, 0x23)), "muted before the start"); }
}

#[test]
fn another_chip_is_not_written_to() {
    for (register, value) in [(0xFD, 0xFF), (0xFE, 0x88)] {
        let mut m = Model::new();
        m.regs[register] = value;
        assert_eq!(start(&mut m), Err(Fault::Chip([m.at(0xFD), m.at(0xFE)])));
        assert!(m.log.is_empty());
    }
}

#[test]
fn a_codec_without_its_clock_a_dead_register_and_a_lost_bus_are_said() {
    let mut m = Model { starts: 9, ..Model::new() };
    assert_eq!(start(&mut m), Err(Fault::State(0x07)));
    for (register, value) in [(0x41, 0x7F), (0x72, 0x1A), (0x0F, 0x40)] {
        let mut m = Model { stuck: Some(register), ..Model::new() };
        assert_eq!(start(&mut m), Err(Fault::Register(register, value, 0xFF)));
    }
    for after in [0, 40, 79, 90] {
        let mut m = Model { lost_after: Some(after), ..Model::new() };
        assert_eq!(start(&mut m), Err(Fault::Bus("no acknowledge")));
        assert_eq!(m.log.len(), after, "nothing after the failed write");
    }
}
