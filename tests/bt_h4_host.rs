//! The UART transport (100004-BLT-0016): H4 framing, the deframer's resync rules, and bt_host's bring-up over a byte
//! pipe against a scripted Broadcom controller (the AP6212A's BCM43430A1 as its ROM answers, by Linux's btbcm), with
//! reads split to single bytes, several packets in one read, noise and a stalled packet. Built by Cargo with bt_host
//! (bt_host/Cargo.toml). Evidence for the transport's logic only: the H5's UART1 and its controller are the board's
//! (MC-12.1).
use bt_host::driver::{self, Bring, Firmware, Port, PortError};
use bt_host::stack::Stack;
use bt_host::uart::{Channel, H4};
use bt_host::{bcm, h4, hci};
use std::collections::VecDeque;

/// Every packet a byte stream gives, read in chunks of the sizes given in turn, `ms` apart.
fn deframe(stream: &[u8], chunks: &[usize], ms: u64) -> (Vec<(u8, Vec<u8>)>, h4::Deframer) {
    let mut d = h4::Deframer::new();
    let mut got = Vec::new();
    let (mut at, mut now, mut i) = (0, 1_000, 0);
    while at < stream.len() {
        let n = chunks[i % chunks.len()].min(stream.len() - at);
        d.feed(now, &stream[at..at + n], |k, p| got.push((k, p.to_vec())));
        (at, now, i) = (at + n, now + ms, i + 1);
    }
    (got, d)
}

fn event(code: u8, params: &[u8]) -> Vec<u8> { [h4::EVENT, code, params.len() as u8].into_iter().chain(params.iter().copied()).collect() }
fn acl(handle: u16, data: &[u8]) -> Vec<u8> {
    let mut p = vec![h4::ACL, handle as u8, (handle >> 8) as u8 | 0x20, data.len() as u8, (data.len() >> 8) as u8];
    p.extend_from_slice(data);
    p
}
fn complete(op: u16, ret: &[u8]) -> Vec<u8> { event(hci::EV_COMMAND_COMPLETE, &[[1, op as u8, (op >> 8) as u8].as_slice(), ret].concat()) }

#[test]
fn commands_and_acl_framed() {
    let mut out = [0u8; 300];
    let n = h4::command(hci::RESET, &[], &mut out);
    assert_eq!(&out[..n], &[0x01, 0x03, 0x0C, 0x00]);
    let n = h4::command(hci::WRITE_INQUIRY_MODE, &[2], &mut out);
    assert_eq!(&out[..n], &[0x01, 0x45, 0x0C, 0x01, 0x02]);
    // An ACL packet goes as the host stack made it, after its indicator.
    let n = h4::frame(h4::ACL, &[0x0B, 0x20, 0x02, 0x00, 0xAA, 0xBB], &mut out);
    assert_eq!(&out[..n], &[0x02, 0x0B, 0x20, 0x02, 0x00, 0xAA, 0xBB]);
}

/// Three packets back to back: Command Complete of Reset, an ACL packet of 300 bytes, a vendor event.
fn three() -> (Vec<u8>, Vec<(u8, Vec<u8>)>) {
    let data: Vec<u8> = (0..300).map(|i| i as u8).collect();
    let packets = [complete(hci::RESET, &[0]), acl(0x0B, &data), event(0xFF, &[0x37, 0x01])];
    (packets.concat(), packets.iter().map(|p| (p[0], p[1..].to_vec())).collect())
}

#[test]
fn packets_survive_any_split_and_merge() {
    let (stream, want) = three();
    // Every read size from a byte to the whole stream, and mixed sizes.
    for size in 1..=stream.len() {
        let (got, d) = deframe(&stream, &[size], 1);
        assert_eq!(got, want, "reads of {}", size);
        assert_eq!((d.skipped, d.rejected, d.stalled, d.packets), (0, 0, 0, 3));
    }
    assert_eq!(deframe(&stream, &[1, 2, 3, 5, 7, 11, 13], 1).0, want);
    // A packet cut where its header ends: two reads, the second bringing the rest.
    for cut in 1..stream.len() {
        let mut d = h4::Deframer::new();
        let mut got = Vec::new();
        d.feed(5, &stream[..cut], |k, p| got.push((k, p.to_vec())));
        d.feed(6, &stream[cut..], |k, p| got.push((k, p.to_vec())));
        assert_eq!(got, want, "cut at {}", cut);
    }
}

#[test]
fn noise_between_packets_is_skipped() {
    let (stream, want) = three();
    // Noise before the first packet and between them: bytes that start no packet.
    let noisy = [&[0x00u8, 0xFF, 0x55, 0x01, 0x03][..], &stream[..7], &[0x00, 0x80], &stream[7..]].concat();
    let (got, d) = deframe(&noisy, &[3], 1);
    assert_eq!(got, want);
    assert_eq!((d.skipped, d.rejected), (7, 0));
}

#[test]
fn a_header_that_cannot_be_is_rejected_and_the_scan_goes_on_inside_it() {
    let reset = complete(hci::RESET, &[0]);
    // A false indicator whose event code is 0: its next byte starts the true event.
    let s = [&[h4::EVENT, 0x00][..], &reset].concat();
    let (got, d) = deframe(&s, &[1], 1);
    assert_eq!(got, vec![(h4::EVENT, reset[1..].to_vec())]);
    assert_eq!((d.rejected, d.packets), (1, 1));
    // A false Command Status of length 2 (a true one has 4), and one Command Complete of length 1. The 2 is an ACL
    // indicator in turn, whose header (the event's start) is rejected as well.
    for (false_header, rejected) in [([h4::EVENT, 0x0F, 2], 2), ([h4::EVENT, 0x0E, 1], 1)] {
        let (got, d) = deframe(&[&false_header[..], &reset].concat(), &[4], 1);
        assert_eq!((got, d.rejected), (vec![(h4::EVENT, reset[1..].to_vec())], rejected), "{:02X?}", false_header);
    }
    // A false ACL indicator: a reserved handle, the boundary flags 0b00 and 0b11, the broadcast flags 0b11, a length
    // past ACL_MAX. The event's own indicator is inside each header, and is found by the scan again.
    for header in [[h4::ACL, 0xFF, 0x2F], [h4::ACL, 0x01, 0x00], [h4::ACL, 0x01, 0x30], [h4::ACL, 0x01, 0xE0], [h4::ACL, 0x01, 0x20]] {
        let mut s = header.to_vec();
        if header[2] == 0x20 { s.extend_from_slice(&[0xFF, 0x07]); }
        s.extend_from_slice(&reset);
        let (got, d) = deframe(&s, &[2], 1);
        assert_eq!(got, vec![(h4::EVENT, reset[1..].to_vec())], "{:02X?}", header);
        assert_eq!(d.rejected, 1);
    }
}

#[test]
fn a_stalled_packet_is_dropped() {
    let reset = complete(hci::RESET, &[0]);
    let mut d = h4::Deframer::new();
    let mut got = Vec::new();
    // An indicator and half a header, then silence: a read that finds nothing 200 ms later drops it.
    d.feed(1_000, &[h4::EVENT, 0x0E], |k, p| got.push((k, p.to_vec())));
    d.feed(1_199, &[], |_, _| {});
    assert!(d.open());
    d.feed(1_200, &[], |_, _| {});
    assert!(!d.open() && d.stalled == 1);
    d.feed(1_210, &reset, |k, p| got.push((k, p.to_vec())));
    assert_eq!(got, vec![(h4::EVENT, reset[1..].to_vec())]);
    // The same when the next bytes come after the gap: the partial goes, the new bytes start afresh.
    d.feed(2_000, &[h4::ACL, 0x0B, 0x20, 0x40], |_, _| {});
    d.feed(2_300, &reset, |k, p| got.push((k, p.to_vec())));
    assert_eq!((got.len(), d.stalled), (2, 2));
    // A packet whose bytes come 10 ms apart is whole.
    for (i, b) in reset.iter().enumerate() { d.feed(3_000 + 10 * i as u64, &[*b], |k, p| got.push((k, p.to_vec()))); }
    assert_eq!((got.len(), d.stalled), (3, 2));
}

/// How the scripted controller behaves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Script { Answers, NoName, VendorEventEach }

const ADDRESS: [u8; 6] = [0x43, 0x29, 0xB7, 0x7D, 0x41, 0x2C];

/// A BCM43430A1 at the far end of a byte pipe: it takes H4 commands written in any pieces, answers each, and gives its
/// bytes in reads of the sizes given in turn.
struct Bcm {
    script: Script, now: u64, from_host: Vec<u8>, to_host: VecDeque<u8>, chunks: Vec<usize>, read: usize,
    ops: Vec<u16>, lines: Vec<String>, noise: bool, acl_from_host: Vec<Vec<u8>>,
}

impl Bcm {
    fn new(script: Script, chunks: &[usize]) -> Self {
        Self { script, now: 500, from_host: Vec::new(), to_host: VecDeque::new(), chunks: chunks.to_vec(), read: 0, ops: Vec::new(), lines: Vec::new(), noise: false, acl_from_host: Vec::new() }
    }
    fn give(&mut self, bytes: &[u8]) { self.to_host.extend(bytes); }
    fn answer(&mut self, op: u16) {
        // Noise before each answer: bytes that start nothing, and a false indicator.
        if self.noise { self.give(&[0x00, 0xFF, h4::EVENT, 0x00]); }
        if self.script == Script::VendorEventEach { self.give(&event(0xFF, &[0x37, 0x01])); }
        match op {
            hci::RESET => self.give(&complete(op, &[0])),
            // HCI and LMP 4.1 (7), its ROM's revision, Broadcom (15), subversion 0x2209.
            hci::READ_LOCAL_VERSION => self.give(&complete(op, &[0, 7, 0x00, 0x00, 7, 15, 0, 0x09, 0x22])),
            hci::READ_LOCAL_NAME if self.script == Script::NoName => {}
            hci::READ_LOCAL_NAME => { let mut r = vec![0]; r.extend_from_slice(b"BCM43430A1"); r.resize(1 + 248, 0); self.give(&complete(op, &r)); }
            hci::READ_BD_ADDR => { let mut r = vec![0]; r.extend_from_slice(&ADDRESS); self.give(&complete(op, &r)); }
            _ => self.give(&complete(op, &[0])),
        }
    }
    fn logged(&self, needle: &str) -> bool { self.lines.iter().any(|l| l.contains(needle)) }
}

impl Channel for Bcm {
    fn write(&mut self, bytes: &[u8]) -> Result<(), PortError> {
        // An ACL packet comes in one write, kept as written.
        if bytes[0] == h4::ACL { self.acl_from_host.push(bytes.to_vec()); return Ok(()); }
        self.from_host.extend_from_slice(bytes);
        // Every whole command packet written so far, answered.
        while self.from_host.len() >= 4 && self.from_host.len() >= 4 + self.from_host[3] as usize {
            assert_eq!(self.from_host[0], h4::COMMAND, "a command's indicator");
            let op = u16::from_le_bytes([self.from_host[1], self.from_host[2]]);
            self.from_host.drain(..4 + self.from_host[3] as usize);
            self.ops.push(op);
            self.answer(op);
        }
        Ok(())
    }
    fn read(&mut self, out: &mut [u8]) -> Result<usize, PortError> {
        let n = self.chunks[self.read % self.chunks.len()].min(out.len()).min(self.to_host.len());
        self.read += 1;
        for b in out[..n].iter_mut() { *b = self.to_host.pop_front().unwrap(); }
        Ok(n)
    }
    fn now(&mut self) -> u64 { self.now }
    fn sleep(&mut self, ms: u64) { self.now += ms; }
    fn say(&mut self, line: core::fmt::Arguments) { self.lines.push(line.to_string()); }
    fn firmware(&mut self, _which: Firmware, _out: &mut [u8]) -> Option<usize> { None }
}

/// The bring-up over the pipe: the address it read.
fn bring_up(h: &mut H4<Bcm>) -> Result<bt_host::buf::Addr, driver::Fail> {
    let mut scratch = vec![0u8; driver::SCRATCH];
    Bring::new().up(h, &mut scratch)
}

#[test]
fn a_broadcom_brought_up_over_the_pipe_in_any_reads() {
    for chunks in [&[1usize][..], &[1, 2, 3, 5, 7, 64], &[4096]] {
        for script in [Script::Answers, Script::VendorEventEach] {
            let mut h = H4::new(Bcm::new(script, chunks));
            // What the line held before the bring-up: noise and half a packet, which the first poll drops.
            h.channel.give(&[0xF0, 0x00, h4::ACL, 0x01, 0x00]);
            h.channel.noise = true;
            let addr = bring_up(&mut h).expect("the bring-up");
            let c = &h.channel;
            assert_eq!(addr, bt_host::buf::Addr(ADDRESS), "{:?} {:?}", script, chunks);
            assert_eq!(c.ops, vec![hci::RESET, hci::READ_LOCAL_VERSION, hci::READ_LOCAL_NAME, hci::READ_BD_ADDR]);
            assert!(c.logged("VERSION: HCI 7 REVISION 0000, LMP 7 SUBVERSION 2209, MANUFACTURER 000F (CORE 4.1, BROADCOM)"), "{:?}", c.lines);
            assert!(c.logged("BROADCOM BCM43430A1 (001.002.009) BUILD 0000: ITS ROM'S FIRMWARE, NO PATCHRAM LOADED"), "{:?}", c.lines);
            assert!(c.logged("LOCAL NAME \"BCM43430A1\"") && c.logged("ADDRESS 2C:41:7D:B7:29:43"), "{:?}", c.lines);
            let (skipped, rejected, stalled, lost) = h.losses();
            // Each answer's noise: bytes skipped and a false event; the half packet before, dropped or rejected.
            assert!(stalled <= 1 && lost == 0 && rejected >= 4 && skipped >= 12, "{} {} {}", skipped, rejected, stalled);
        }
    }
}

#[test]
fn what_the_line_held_before_the_bring_up_is_dropped() {
    // Half a Command Complete left on the line: taken as the start of Reset's answer it would hide it.
    let mut h = H4::new(Bcm::new(Script::Answers, &[4096]));
    h.channel.give(&[h4::EVENT, hci::EV_COMMAND_COMPLETE]);
    bring_up(&mut h).expect("the bring-up");
    assert_eq!(h.losses(), (0, 0, 1, 0));
}

#[test]
fn a_controller_that_does_not_give_its_name_is_still_up() {
    let mut h = H4::new(Bcm::new(Script::NoName, &[16]));
    let addr = bring_up(&mut h).expect("the bring-up");
    assert_eq!(addr, bt_host::buf::Addr(ADDRESS));
    assert!(h.channel.logged(&format!("LOCAL NAME NOT READ: Timeout({})", hci::READ_LOCAL_NAME)), "{:?}", h.channel.lines);
}

#[test]
fn the_quiet_path_over_the_pipe() {
    let mut h = H4::new(Bcm::new(Script::Answers, &[1, 2, 3, 5, 7, 64]));
    let mut bring = Bring::new();
    let mut scratch = vec![0u8; driver::SCRATCH];
    bring.up(&mut h, &mut scratch).unwrap();
    assert!(driver::start(&mut h, &mut bring, Stack::new(), false, 64).unwrap().is_none());
    assert_eq!(h.channel.ops[4..], [hci::SET_EVENT_MASK, hci::WRITE_INQUIRY_MODE]);
}

#[test]
fn events_and_acl_in_one_read_go_each_to_its_own_poll() {
    let mut h = H4::new(Bcm::new(Script::Answers, &[4096]));
    // The first poll starts the line.
    h.events(&mut |_| {}).unwrap();
    let data: Vec<u8> = (0..1021).map(|i| i as u8).collect();
    let (ev1, a1, ev2, a2) = (complete(hci::RESET, &[0]), acl(0x0B, &data), event(hci::EV_NUMBER_OF_COMPLETED_PACKETS, &[1, 0x0B, 0, 1, 0]), acl(0x0C, b"hi"));
    h.channel.give(&[ev1.clone(), a1.clone(), ev2.clone(), a2.clone()].concat());
    let mut events = Vec::new();
    h.events(&mut |p| events.push(p.to_vec())).unwrap();
    assert_eq!(events, vec![ev1[1..].to_vec(), ev2[1..].to_vec()]);
    let mut acls = Vec::new();
    h.acl_in(&mut |p| acls.push(p.to_vec())).unwrap();
    assert_eq!(acls, vec![a1[1..].to_vec(), a2[1..].to_vec()]);
    // The ACL queue holds four of the controller's largest packets; a fifth waiting is lost and counted.
    for _ in 0..5 { h.channel.give(&a1); }
    h.events(&mut |_| {}).unwrap();
    assert_eq!(h.acl.lost, 1);
    // Commands and ACL packets out, each after its indicator.
    let mut out = [0u8; 8];
    let n = hci::command(hci::RESET, &[], &mut out);
    h.command(&out[..n]).unwrap();
    assert_eq!(h.channel.ops.last(), Some(&hci::RESET));
    h.acl_out(&a2[1..]).unwrap();
    assert_eq!(h.channel.acl_from_host, vec![a2]);
}

#[test]
fn broadcom_names() {
    assert_eq!(bcm::chip(0x2209), Some("BCM43430A1"));
    assert_eq!(bcm::chip(0x1234), None);
    assert_eq!(bcm::firmware(0x2209, 0x0100), (1, 2, 9, 256));
    assert_eq!((hci::core_version(7), hci::core_version(11), hci::manufacturer(15), hci::manufacturer(93)), ("4.1", "5.2", "BROADCOM", "REALTEK"));
    assert_eq!(hci::local_name(&[0, b'a', b'b', 0, b'c']), Some(&b"ab"[..]));
    assert_eq!(hci::local_name(&[1, b'a']), None);
}
