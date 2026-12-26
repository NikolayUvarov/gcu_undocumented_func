// The real bt_hci PIO adapter and bt_host H4 on synthetic UART registers, 100005-MOB-0075.
#[path = "../../bt_hci/src/jr510.rs"] mod jr510;
use jr510::{version, Error, Uart};
use std::collections::VecDeque;

const REPLY: [u8; 15] = [4,14,12,1,1,16,0,9,0x34,0x12,9,0x56,0,0x78,0x56];

struct Model {
    now: u64, tx: Vec<u8>, rx: VecDeque<u8>, response: Vec<u8>,
    ready_at: u64, cts_at: u64, line: u32, control: u32, fault: u32, frozen: bool,
    burst: bool, divisor_after_tx: bool, modem_down: bool,
}

fn model() -> Model {
    Model { now: 0, tx: vec![], rx: VecDeque::new(), response: REPLY.to_vec(),
        ready_at: 0, cts_at: 0, line: 3, control: 0x22, fault: 0, frozen: false,
        burst: false, divisor_after_tx: false, modem_down: false }
}

impl Uart for &mut Model {
    fn read32(&mut self, offset: usize) -> u32 {
        match offset {
            0 => { self.ready_at = self.now + u64::from(!self.burst); u32::from(self.rx.pop_front().unwrap()) }
            4 => 0, 12 if self.divisor_after_tx && self.tx.len() == 4 => 0x83,
            12 => self.line, 16 => self.control,
            20 => 0x20 | self.fault | u32::from(!self.rx.is_empty() && self.now >= self.ready_at),
            24 if self.modem_down => u32::MAX,
            24 => if self.now >= self.cts_at { 0x10 } else { 0 },
            _ => panic!("unexpected register {offset}"),
        }
    }
    fn transmit(&mut self, byte: u8) {
        assert!(self.now >= self.cts_at);
        self.tx.push(byte);
        if self.tx.len() == 4 { self.rx.extend(self.response.iter().copied()); }
    }
    fn now(&mut self) -> u64 { self.now }
    fn wait_ms(&mut self, ms: u64) { if !self.frozen { self.now += ms; } }
}

#[test]
fn read_local_version_only_with_cts_and_a_fragmented_reply() {
    let mut m = model();
    m.cts_at = 12;
    let v = version(&mut m).unwrap();
    assert_eq!(m.tx, [1,1,16,0]);
    assert_eq!((v.hci, v.hci_rev, v.lmp, v.manufacturer, v.lmp_subver), (9,0x1234,9,0x56,0x5678));
}

#[test]
fn refuse_a_bad_line_or_a_stale_answer_before_the_first_command() {
    for (mut m, why) in [
        (Model { line: 0x83, ..model() }, Error::Configuration),
        (Model { control: 2, ..model() }, Error::Configuration),
        (Model { fault: 2, ..model() }, Error::Line),
        (Model { rx: REPLY.into(), ..model() }, Error::Busy),
        (Model { cts_at: 101, frozen: true, ..model() }, Error::Line),
    ] {
        assert_eq!(version(&mut m).unwrap_err(), why);
        assert!(m.tx.is_empty());
    }
}

#[test]
fn a_foreign_or_failed_completion_cannot_identify_the_controller() {
    for (index, byte) in [(4,2), (6,1)] {
        let mut m = model();
        m.response[index] = byte;
        assert_eq!(version(&mut m).unwrap_err(), Error::Reply);
    }
}

#[test]
fn finite_wait_for_a_silent_controller_even_without_clock_progress() {
    let mut m = Model { frozen: true, response: vec![], ..model() };
    assert_eq!(version(&mut m).unwrap_err(), Error::Timeout);
    assert_eq!(m.tx, [1,1,16,0]);
}

#[test]
fn bytes_arriving_while_cts_is_low_cannot_answer_an_unsent_request() {
    let mut m = Model { cts_at: 7, rx: REPLY.into(), ready_at: 3, response: vec![], ..model() };
    assert_eq!(version(&mut m).unwrap_err(), Error::Line);
    assert!(m.tx.is_empty());
    assert_eq!(m.rx.len(), REPLY.len());
}

#[test]
fn an_unreadable_modem_register_never_counts_as_cts() {
    let mut m = Model { modem_down: true, ..model() };
    assert_eq!(version(&mut m).unwrap_err(), Error::Line);
    assert!(m.tx.is_empty());
}

#[test]
fn refuse_the_divisor_bank_before_reading_a_reply() {
    let mut m = Model { divisor_after_tx: true, ..model() };
    assert_eq!(version(&mut m).unwrap_err(), Error::Line);
    assert_eq!(m.rx.len(), REPLY.len());
}

#[test]
fn exactly_one_complete_reply_even_at_the_fifo_boundary() {
    let mut m = Model { burst: true, ..model() };
    assert_eq!(version(&mut m).unwrap().hci_rev, 0x1234);
    for extra in [&[4][..], &[2, 1], &REPLY, &[0]] {
        let mut m = Model { burst: true, ..model() };
        m.response.extend_from_slice(extra);
        assert_eq!(version(&mut m).unwrap_err(), Error::Reply, "{extra:?}");
    }
}
