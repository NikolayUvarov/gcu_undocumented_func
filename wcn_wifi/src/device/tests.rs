//! Synthetic CE hardware. Only host-written descriptors select the address for a simulated copy.
extern crate std;
use super::*;
use crate::ce::{REG_DR_SIZE, REG_SR_SIZE};
use std::{cell::RefCell, collections::{BTreeMap, VecDeque}, rc::Rc, vec, vec::Vec};

const BASE: u32 = 0xb700_0000;
const AP: [u8; 6] = [2, 0, 0, 0, 0, 2];
const CREDIT: [u8; 16] = [0, 2, 8, 0, 8, 0, 0, 0, 1, 4, 0, 0, 1, 1, 0, 0];
// A timeout in one synthetic device must not advance another test's clock.
fn now() -> usize {
    std::thread_local! { static TICK: core::cell::Cell<usize> = const { core::cell::Cell::new(0) }; }
    TICK.with(|tick| tick.replace(tick.get().wrapping_add(1)))
}

#[test]
fn concurrent_devices_do_not_share_ticks() {
    let start = now();
    std::thread::spawn(|| {
        for expected in 0..4096 { assert_eq!(now(), expected); }
    }).join().unwrap();
    assert_eq!(now(), start.wrapping_add(1));
}

fn settle(ms: usize) { assert_eq!(ms, 120); }

fn htc_packet(ep: u8, bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![ep, 0, bytes.len() as u8, (bytes.len() >> 8) as u8, 0, 0, 0, 0];
    out.extend_from_slice(bytes);
    out
}

fn endpoint() -> Htc {
    let mut htc = Htc::new();
    let mut buf = [0; 64];
    htc.on_rx(&htc_packet(0, &[1, 0, 2, 0, 136, 8, 22, 0, 0, 0, 0, 0])).unwrap();
    for (id, req, ep, n) in [(htc::SVC_WMI_CONTROL, 1, 1, 248), (htc::SVC_HTT_DATA, 3, 2, 208)] {
        htc.build_connect_service(id, &mut buf).unwrap();
        htc.on_rx(&htc_packet(0, &[3, 0, 0, req, 0, ep, n, 7, 0, 0, 0, 0])).unwrap();
    }
    htc.build_setup_complete(&mut buf).unwrap();
    htc
}

struct Memory(Rc<RefCell<Vec<u32>>>);
impl Pool for Memory {
    fn base(&self) -> u64 { BASE as u64 }
    fn len(&self) -> usize { SURVEY_POOL_SIZE }
    fn load(&self, at: usize) -> u32 { self.0.borrow()[at / 4] }
    fn store(&mut self, at: usize, value: u32) { self.0.borrow_mut()[at / 4] = value; }
    fn barrier(&self) {}
}

struct Fabric {
    ram: Memory,
    registers: BTreeMap<usize, u32>,
    incoming: [VecDeque<Vec<u8>>; 2],
    sent: Vec<u32>,
    frames: Vec<(u16, usize)>,
    fault: &'static str,
}

impl Fabric {
    fn new() -> (Self, Memory) {
        let ram = Memory(Rc::new(RefCell::new(vec![0; SURVEY_POOL_SIZE / 4])));
        let mut registers = BTreeMap::new();
        for (pipe, ring, size, slot) in [(1, 1024, 32, 1), (2, 0, 64, 63), (3, 5120, 32, 4), (4, 2048, 32, 2)] {
            let ce = ce_base(pipe);
            for (key, value) in [(REG_SR_WR_INDEX, slot), (REG_CURRENT_SRRI, slot), (REG_DR_WR_INDEX, slot),
                (REG_CURRENT_DRRI, slot), (if pipe < 3 { REG_DR_SIZE } else { REG_SR_SIZE }, size),
                (if pipe < 3 { REG_DR_BA_LO } else { REG_SR_BA_LO }, BASE + ring)] {
                registers.insert(ce + key, value);
            }
        }
        (Self { ram: Memory(ram.0.clone()), registers, incoming: Default::default(), sent: vec![], frames: vec![], fault: "" }, ram)
    }

    fn return_copy(&mut self) {
        let ce = ce_base(4);
        let next = self.read32(ce + REG_SR_WR_INDEX);
        assert_ne!(self.read32(ce + REG_CURRENT_SRRI), next);
        self.registers.insert(ce + REG_CURRENT_SRRI, next);
    }

    fn tx_status(&mut self, id: u16, status: u8) {
        let [lo, hi] = id.to_le_bytes();
        self.queue(1, htc_packet(2, &[7, status, 1, 0, lo, hi, 0, 0]));
    }

    fn queue(&mut self, pipe: usize, packet: Vec<u8>) {
        let producer = ce_base(pipe) + REG_SR_WR_INDEX;
        let size = if pipe == 1 { 32 } else { 64 };
        self.registers.insert(producer, (self.read32(producer) + 1) % size);
        self.incoming[pipe - 1].push_back(packet);
    }

    fn report(&mut self, id: u32, kind: u16, header: &[u8], trailing: Option<(u16, &[u8])>) {
        let mut buf = [0; 512];
        let mut w = WmiWriter::new(&mut buf, id).unwrap();
        w.tlv(kind, header).unwrap();
        if let Some((tag, body)) = trailing { w.tlv(tag, body).unwrap(); }
        let len = w.finish();
        self.queue(2, htc_packet(1, &buf[..len]));
    }

    fn command(&mut self, addr: usize) {
        let command = self.ram.load(addr + 8);
        if command == wmi::WMI_VDEV_DOWN_CMDID && self.fault == "tx-held" {
            assert_eq!(self.ram.load(self.frames.last().unwrap().1), 0, "DOWN before TX retirement");
        }
        let compare = self.fault.starts_with("w8b-air");
        let measured = self.fault.starts_with("w8b-join");
        let active = measured && self.sent.contains(&0x5006);
        let cap = match self.fault {
            _ if compare && self.sent.contains(&0x5006) => 2u32,
            "low" | "w8b-vdev-low" | "w8b-first-empty-low" | "w8b-low-stale" | "w8b-low-start" => 2u32,
            _ => 5,
        };
        self.sent.push(command);
        self.queue(2, CREDIT.to_vec());
        match command {
            0x3a001 => {
                if self.fault == "country-timeout" { return; }
                assert_eq!(self.ram.load(addr + 12), (607 << 16) | 8);
                assert_eq!(self.ram.load(addr + 20), u32::from_le_bytes(*b"UZ\0\0"));
                let mut head = [0; 56];
                head[8..10].copy_from_slice(b"UZ");
                head[12] = 1;
                head[32] = 20;
                head[36] = 40;
                head[48] = 1;
                let mut rule = [0; 16];
                rule[..4].copy_from_slice(&(608u32 << 16 | 12).to_le_bytes());
                rule[4..8].copy_from_slice(&(2402u32 | 2482 << 16).to_le_bytes());
                rule[8] = 40;
                rule[10] = 20;
                match self.fault {
                    "alpha" => head[8] = b'X',
                    "passive" => rule[12] = 1,
                    "radar" => rule[12] = 2,
                    "denied" => head[0] = 3,
                    "wrong-count" => head[48] = 3,
                    "narrow" => rule[8] = 10,
                    "low" => rule[10] = 2,
                    _ => (),
                }
                self.report(0x3a001, 609, &head, Some((18, &rule)));
            }
            0x4003 => {
                assert_eq!(self.ram.load(addr + 12), (82 << 16) | 12);
                assert_eq!(self.ram.load(addr + 16), 0);
                assert_eq!(self.ram.load(addr + 20), 3);
                let lower = self.sent.ends_with(&[0x16001, 0x4003]);
                if lower { assert!(self.fault.starts_with("w8b-step")); }
                assert_eq!(self.ram.load(addr + 24), if lower { 4 } else { 2 * cap });
            }
            0x3003 if self.sent.ends_with(&[0x5006, 0x3003]) => {
                assert_eq!(self.fault, "w8b-join-flow");
                assert_eq!(self.ram.load(addr + 12), (79 << 16) | 4);
                assert_eq!(self.ram.load(addr + 16), 4);
                assert_eq!(self.ram.load(addr + 20), (18 << 16) | 112);
                for (i, mhz) in [2412, 2437, 2447, 2462].into_iter().enumerate() {
                    let entry = addr + 24 + 28 * i;
                    assert_eq!(core::array::from_fn::<_, 7, _>(|j| self.ram.load(entry + 4 * j)),
                        [(80 << 16) | 24, mhz, mhz, 0, 0x281, 0, 0]);
                }
            }
            0x3003 => {
                if compare && cap == 2 {
                    assert!(self.sent.ends_with(&[0x5006, 0x4003, 0x3003]));
                } else { assert_eq!(self.sent, [0x3a001, 0x4003, 0x3003]); }
                let expected = cap;
                assert_eq!(core::array::from_fn::<_, 10, _>(|i| self.ram.load(addr + 12 + 4 * i)), [
                    (79 << 16) | 4, 1, (18 << 16) | 28, (80 << 16) | 24,
                    2447, 2447, 0, 0x281, (2 * expected) * 0x10100, expected << 8,
                ]);
            }
            wmi::WMI_MGMT_TX_SEND_CMDID => {
                assert!(compare);
                let id = self.ram.load(addr + 20);
                let total = self.sent.iter().filter(|&&x| x == wmi::WMI_MGMT_TX_SEND_CMDID).count();
                assert_eq!(total, 1 + id as usize);
                assert!(id < 144);
                assert_eq!(cap, if id < 72 { 5 } else { 2 });
                let ordinal = id % 72;
                assert_eq!(self.ram.load(addr + 12), 422 << 16 | 28);
                let offset = crate::station::management::OFFSET;
                assert_eq!(self.ram.load(addr + 28), BASE + offset as u32);
                let frame: Vec<u8> = (0..64).step_by(4).flat_map(|i| self.ram.load(offset+i).to_le_bytes()).collect();
                assert_eq!(&frame[..2], &[0x40, 0]);
                assert_eq!(&frame[4..10], &[255; 6]);
                assert_eq!(&frame[10..16], &[2, 0, 0, 0, 0, 1]);
                assert_eq!(&frame[16..22], &[255; 6]);
                assert_eq!(&frame[24..26], &[0, 17]);
                assert_eq!(&frame[26..43], std::format!("MIND-B54-UZ8-{cap}-{ordinal:02}").as_bytes());
                let mut reply = [0; 16];
                reply[0] = id as u8;
                if id == 1 {
                    match self.fault {
                        "w8b-air-timeout" => return,
                        "w8b-air-id" => reply[0] = 0,
                        "w8b-air-error" => reply[4] = 1,
                        _ => {}
                    }
                }
                self.report(0x7006, 423, &reply, None);
            }
            0x5008 if compare || measured => {
                let key = if self.sent.ends_with(&[0x5003, 0x5008]) { 0x38 } else { 0x65 };
                assert_eq!(core::array::from_fn::<_, 4, _>(|i| self.ram.load(addr + 12 + 4 * i)),
                    [(95 << 16) | 12, 0, key, cap]);
            }
            0x5008 => {
                if self.sent.ends_with(&[0x16001, 0x5008]) {
                    let raw = if self.sent.len() == 7 { 4 } else { 2 };
                    assert_eq!(core::array::from_fn::<_, 4, _>(|i| self.ram.load(addr + 12 + 4 * i)),
                        [(95 << 16) | 12, 0, 0x38, raw]);
                    return;
                }
                assert_eq!(self.sent, [0x3a001, 0x4003, 0x3003, 0x5003, 0x5008]);
                assert_eq!(core::array::from_fn::<_, 4, _>(|i| self.ram.load(addr + 12 + 4 * i)),
                    [(95 << 16) | 12, 0, 0x38, cap]);
            }
            0x501e => {
                assert_eq!(self.sent, [0x3a001, 0x4003, 0x3003, 0x5003, 0x5008, 0x400c, 0x16001, 0x501e]);
                assert_eq!(self.ram.load(addr + 12), (640 << 16) | 4);
                assert_eq!(self.ram.load(addr + 16), 0);
                let mut body = [0; 8];
                body[..4].copy_from_slice(&(2 * cap).to_le_bytes());
                match self.fault {
                    "w8b-vdev-late" => return,
                    "w8b-vdev-short" => self.report(0x500a, 641, &body[..4], None),
                    "w8b-vdev-tag" => self.report(0x500a, 640, &body, None),
                    "w8b-vdev-extra" => self.report(0x500a, 641, &body, Some((16, &[]))),
                    _ => {
                        if self.fault == "w8b-vdev-id" { body[4] = 1; }
                        if self.fault == "w8b-vdev-high" { body[0] = 30; }
                        self.report(0x500a, 641, &body, None);
                    }
                }
            }
            0x400c => {
                assert_eq!(self.ram.load(addr + 12), (171 << 16) | 8);
                if self.sent.ends_with(&[0x401b, 0x400c]) {
                    assert!(self.fault.starts_with("w8b-first") || self.fault == "w8b-no-stop");
                    assert_eq!(self.ram.load(addr + 16), 1);
                    assert_eq!(self.ram.load(addr + 20), 1);
                    if self.fault == "w8b-first-late" { return; }
                    let mut head = [0; 100];
                    head[4..8].copy_from_slice(&2447u32.to_le_bytes());
                    head[8] = 1;
                    if matches!(self.fault, "w8b-first-empty" | "w8b-first-empty-low") {
                        head[96] = 1;
                        self.report(0x4001, 37, &head, Some((0, &[])));
                        return;
                    }
                    head[16] = 10;
                    head[24] = 10;
                    head[28] = 12;
                    head[32] = 1;
                    head[96] = u8::from(self.fault != "w8b-first-soc");
                    let len = if self.fault == "w8b-first-no-id" { 96 } else { 100 };
                    self.report(0x4001, 37, &head[..len], Some((17, &[10; 12])));
                    return;
                }
                assert_eq!(self.ram.load(addr + 16), 0);
                assert_eq!(self.ram.load(addr + 20), 1);
                let mut head = [0; 100];
                head[4..8].copy_from_slice(&2447u32.to_le_bytes());
                head[8] = 1;
                head[16] = 10;
                head[24] = 10;
                head[28] = 12;
                head[32] = 1;
                match self.fault {
                    "gain" => head[20] = 3,
                    "over-limit" => head[24] = 11,
                    "other-channel" | "w8b-join-channel" => head[4] ^= 1,
                    "missing" => return,
                    _ => (),
                }
                if self.fault.starts_with("stats-") || self.fault.starts_with("w8b")
                    || matches!(self.fault, "no-table" | "empty-table" | "wrong-tag") { head[12..].fill(0); }
                let table: Option<(u16, &[u8])> = match self.fault {
                    "no-table" => None,
                    fault if fault.starts_with("w8b") => Some((0, &[])),
                    fault if fault.starts_with("stats-") => None,
                    "empty-table" => Some((17, &[])),
                    "wrong-tag" => Some((16, &[1, 2, 3, 4])),
                    _ => Some((17, &[10; 12])),
                };
                self.report(0x4001, 37, &head, table);
            }
            0x401b => {
                assert_eq!(self.ram.load(addr + 12), (482 << 16) | 20);
                assert_eq!(core::array::from_fn::<_, 5, _>(|i| self.ram.load(addr + 16 + 4 * i)), [1, 1, 0, 0, 3]);
                if self.fault == "w8b-late" { return; }
                let id = if self.fault == "w8b-wrong-id" { 2u32 }
                    else { u32::from(self.fault != "w8b") };
                let numbers = if self.fault == "w8b-first-empty-low" { [0; 8] } else { [10, 0, 0, 0, 2, 0, 0, 0] };
                let size = if self.fault == "w8b-short" { 4 } else { 8 };
                self.report(0x400e, 476, &id.to_le_bytes(), Some((16, &numbers[..size])));
            }
            0x16001 => {
                assert_eq!(self.ram.load(addr + 12), (143 << 16) | 20);
                assert_eq!(self.ram.load(addr + 16), 4);
                for i in (20..36).step_by(4) { assert_eq!(self.ram.load(addr + i), 0); }
                if matches!(self.fault, "stats-timeout" | "w8b-timeout") { return; }
                let mut head = [0; 56];
                head[0] = 4;
                head[4] = 1;
                let mut data = [0x5a; 256];
                let second = self.sent.ends_with(&[0x16001, 0x4003, 0x16001]);
                let vdev = self.sent.ends_with(&[0x5008, 0x16001]);
                let reported = if measured {
                    if active && self.fault == "w8b-join-high" { 12 }
                    else if !active && self.fault == "w8b-join-low" { 4 }
                    else { 2 * cap }
                } else if compare {
                    if self.fault == "w8b-air-stale" && cap == 2 { 10 } else { 2 * cap }
                } else if vdev {
                    let first = self.sent.len() == 8;
                    match self.fault {
                        "w8b-vstep-half" => if first { 4 } else { 2 },
                        "w8b-vstep-dbm" => if first { 8 } else { 4 },
                        "w8b-vstep-over" => 12,
                        "w8b-vstep-gap" => 6,
                        "w8b-vstep-late" => return,
                        "w8b-vstep-last" if !first => return,
                        _ => 10,
                    }
                } else { match (self.fault, second) {
                    ("w8b-step-late", true) => return,
                    ("w8b-step-first", false) | ("w8b-step", true) | ("w8b-step-stop", true) => 4,
                    ("w8b-step-high", true) => 12,
                    ("w8b-low-stale", _) => 10,
                    _ => 2 * cap,
                } };
                data[24..28].copy_from_slice(&reported.to_le_bytes());
                let mut size = if (compare || measured) && self.fault != "w8b-air-size" { 240 } else { data.len() };
                match self.fault {
                    "w8b-vstep-short" if vdev => size = 24,
                    "w8b-vstep-changed" if vdev => size = 240,
                    "stats-other" => head[0] = 8,
                    "stats-pdev" => head[28] = 1,
                    "stats-short" => size = 24,
                    "stats-empty" => { head[4] = 0; size = 0; }
                    "stats-incomplete" => head[47] = 128,
                    "stats-over" => data[24] = 42,
                    _ => (),
                }
                let mut packet = [0; 400];
                let mut w = WmiWriter::new(&mut packet, 0x1d004).unwrap();
                w.tlv(70, &head).unwrap().tlv(17, &data[..size]).unwrap().tlv(544, &[0; 4]).unwrap();
                for _ in 0..3 { w.tlv(18, &[]).unwrap(); }
                if self.fault == "stats-tail" { w.tlv(18, &[]).unwrap(); }
                let n = w.finish();
                self.queue(2, htc_packet(1, &packet[..n]));
            }
            0x3001 => {
                let scan_id = self.ram.load(addr + 16);
                let count = self.ram.load(addr + 16 + 64) as usize;
                assert_eq!(self.ram.load(addr + 16 + 24), 160);
                assert_eq!(self.ram.load(addr + 16 + 56), 0x31);
                for i in 0..count + 2 {
                    let mut head = [0; 24];
                    head[0] = if i == 0 { 1 } else if i > count { 2 } else { 8 };
                    if head[0] == 8 {
                        if self.fault == "partial" && i == 1 { continue; }
                        let freq = self.ram.load(addr + 120 + (i-1) * 4);
                        head[8..12].copy_from_slice(&freq.to_le_bytes());
                    }
                    head[12..16].copy_from_slice(&wmi::SCAN_REQUEST.to_le_bytes());
                    head[16..20].copy_from_slice(&scan_id.to_le_bytes());
                    self.report(0x3001, 36, &head, None);
                }
            }
            0x5003 => {
                if self.fault.starts_with("w8b-join-flow") && (!active || self.fault != "w8b-join-flow-no-active") {
                    let mut flow = flow_map();
                    if active { flow[12] = 21; }
                    self.queue(1, htc_packet(2, &flow));
                }
                let checking = self.sent.ends_with(&[0x4003, 0x5003])
                    || self.sent.ends_with(&[0x4003, 0x3003, 0x5003]);
                assert_eq!(self.ram.load(addr + 8 + 76), u32::from(checking));
                assert_eq!(self.ram.load(addr + 8 + 96), if checking { 0x281 } else { 0x201 });
                let half = 2 * cap;
                assert_eq!(self.ram.load(addr + 108), half << 8 | half << 16);
                assert_eq!(self.ram.load(addr + 112), (half / 2) << 8);
                if self.fault.starts_with("stats-") || self.fault.starts_with("w8b") {
                    let mut started = [0; 44];
                    if self.fault.starts_with("w8b") && self.fault != "w8b-no-mask" { started[16] = 1; }
                    if self.fault == "w8b-pdev" { started[24..28].copy_from_slice(&1u32.to_le_bytes()); }
                    started[28] = u8::from(self.fault.starts_with("stats-"));
                    if self.fault != "stats-empty" {
                        started[36] = if self.fault == "w8b-air-start" { 7 } else if self.fault == "w8b-low-start" { 5 } else { cap as u8 };
                    }
                    if active && self.fault == "w8b-join-start" { started[36] = 6; }
                    if active && self.fault == "w8b-join-short" {
                        self.report(0x5001, 40, &started[..16], None);
                        return;
                    }
                    self.report(0x5001, 40, &started, None);
                    return;
                }
                let mut reply = vec![1, 0x50, 0, 0, 16, 0, 40, 0];
                reply.extend_from_slice(&[0; 16]);
                if self.fault == "denial" { reply[20] = 1; }
                self.queue(2, htc_packet(1, &reply));
            }
            0x9001 => {
                assert!(active);
                assert!(self.sent.ends_with(&[0x5008, 0x5008, 0x16001, 0x9001]));
                assert_eq!(self.ram.load(addr) >> 16, 16);
                assert_eq!(self.ram.load(addr + 12), (108 << 16) | 8);
                assert_eq!(self.ram.load(addr + 16), 0);
                assert_eq!(self.ram.load(addr + 20), 0);
            }
            0x6001 => {
                if self.fault == "flow-first" { self.queue(1, htc_packet(2, &flow_map())); }
                for id in [9, 7] {
                    let mut map = vec![3, 0, id, 0];
                    map.extend_from_slice(&AP);
                    map.extend_from_slice(&[0; 2]);
                    if self.fault == "map" { map[8] ^= 1; }
                    if self.fault == "map-vdev" { map[1] = 1; }
                    if self.fault == "map-id" { map[3] = 8; }
                    if self.fault == "map-tail" { map[11] = 1; }
                    if self.fault == "map-twice" { map[2] = 9; }
                    if self.fault == "map-short" { map.truncate(4); }
                    if self.fault == "map-freq" {
                        map = vec![0x15, 0, 0, 0];
                        for v in [2412u32, 2412, 0, 0] { map.extend_from_slice(&v.to_le_bytes()); }
                    }
                    self.queue(1, htc_packet(2, &map));
                }
            }
            0x6002 => {
                if self.fault.starts_with("deleted") {
                    let mut data = [0; 12];
                    data[4..10].copy_from_slice(&AP);
                    match self.fault {
                        "deleted-peer" => data[4] ^= 2,
                        "deleted-vdev" => data[0] = 1,
                        "deleted-padding" => data[11] = 1,
                        "deleted-twice" => self.report(0x6007, 451, &data, None),
                        _ => {}
                    }
                    self.report(0x6007, if self.fault == "deleted-tag" { 450 } else { 451 }, &data, None);
                }
                for id in [7, 9] { self.queue(1, htc_packet(2, &[4, 0, id, 0])); }
                if matches!(self.fault, "late-map" | "late-map-rekey") { self.queue(1, htc_packet(2, &[4, 0, 255, 7])); }
            }
            0x5006 => {
                let late = active && self.fault.starts_with("w8b-join-flow-late");
                if self.fault.starts_with("w8b-join-flow") && self.fault != "w8b-join-flow-no-stop" && !late {
                    let mut packet = [0; 16];
                    packet[0] = 0x19;
                    packet[12] = if self.fault == "w8b-join-flow-id" { 22 } else if active { 21 } else { 17 };
                    if self.fault == "w8b-join-flow-data" { packet[0] = 0x12; }
                    self.queue(1, htc_packet(2, &packet));
                }
                if self.fault == "w8b-vdev-late" { self.report(0x500a, 641, &[0; 8], None); }
                if self.fault == "w8b-first-late" { self.report(0x4001, 37, &[0; 100], Some((17, &[10; 12]))); }
                if self.fault == "w8b-late" { self.report(0x400e, 476, &[0; 4], Some((16, &[0; 8]))); }
                if matches!(self.fault, "w8b-step-late" | "w8b-vstep-last" | "w8b-vstep-late") { self.report(0x1d004, 70, &[0; 56], None); }
                if !matches!(self.fault, "deleted-no-stop" | "w8b-no-stop" | "w8b-step-stop" | "w8b-air-stop" | "w8b-join-stop") { self.queue(2, htc_packet(1, &[2, 0x50, 0, 0, 4, 0, 41, 0, 0, 0, 0, 0])); }
                if late || active && self.fault == "w8b-join-flow-data" {
                    let mut deleted = [0; 12];
                    deleted[4..10].copy_from_slice(&AP);
                    if self.fault == "w8b-join-flow-late-peer" { deleted[4] ^= 2; }
                    let id = if self.fault == "w8b-join-flow-late-other" { 0x6008 } else { 0x6007 };
                    self.report(id, 451, &deleted, None);
                    if self.fault == "w8b-join-flow-late-stats" {
                        self.report(wmi::WMI_UPDATE_STATS_EVENTID, 71, &[0; 8], None);
                    }
                }
            }
            0x5005 | 0x5007 => {}
            _ => panic!("unexpected command"),
        }
    }
}

impl CeBus for Fabric {
    fn read32(&self, reg: usize) -> u32 { *self.registers.get(&reg).unwrap_or(&0) }
    fn write32(&mut self, reg: usize, next: u32) {
        let pipe = (1..=4).find(|&p| reg == ce_base(p) + if p < 3 { REG_DR_WR_INDEX } else { REG_SR_WR_INDEX }).unwrap();
        let base = ce_base(pipe);
        let slot = self.registers.insert(reg, next).unwrap();
        let ring = self.read32(base + if pipe < 3 { REG_DR_BA_LO } else { REG_SR_BA_LO });
        let desc = (ring - BASE + 16 * slot) as usize;
        let addr = (self.ram.load(desc) - BASE) as usize;
        if self.fault == "timeout" || self.fault == "w8b-join-flow-copy" && pipe == 1 && self.sent.last() == Some(&0x5006) { return; }
        match pipe {
            1 | 2 => {
                let msg = self.incoming[pipe - 1].pop_front().unwrap();
                if pipe == 2 && msg[8..12] == wmi::WMI_UPDATE_STATS_EVENTID.to_le_bytes() {
                    if self.fault == "w8b-join-flow-late-stats" {
                        let mut release = [0; 16];
                        release[0] = 0x19;
                        release[12] = 21;
                        self.queue(1, htc_packet(2, &release));
                    }
                    if self.fault == "tx-after-stats" { self.tx_status(self.frames.last().unwrap().0, 0); }
                }
                if pipe == 2 && msg[8..12] == 0x6007u32.to_le_bytes() {
                    if self.fault == "w8b-join-flow-late-copy" { return; }
                    if self.fault == "w8b-join-flow-late-release" {
                        let mut release = [0; 16];
                        release[0] = 0x19;
                        release[12] = 21;
                        self.queue(1, htc_packet(2, &release));
                    }
                }
                for (i, word) in msg.chunks_exact(4).enumerate() {
                    self.ram.store(addr + i * 4, u32::from_le_bytes(word.try_into().unwrap()));
                }
                if self.fault == "address" { self.ram.store(desc, BASE); }
                self.ram.store(desc + 8, msg.len() as u32);
                self.registers.insert(base + REG_CURRENT_DRRI, next);
            }
            3 => {
                self.command(addr);
                if self.fault == "w8b-join-ps-copy" && self.sent.last() == Some(&0x9001) { return; }
            }
            4 => match self.ram.load(addr + 8) as u8 {
                6 => {}
                1 => {
                    let id = (self.ram.load(addr + 12) >> 16) as u16;
                    let ext = (self.ram.load(addr + 16) - BASE) as usize;
                    self.frames.push((id, (self.ram.load(ext + 24) - BASE) as usize));
                    // The test releases the copy and returns the HTT status independently.
                    if self.fault == "tx-held" { return; }
                    if self.fault.starts_with("late-map") {
                        let mut map = vec![3, 0, 255, 7];
                        map.extend_from_slice(&AP);
                        map.extend_from_slice(&[0; 2]);
                        if self.fault == "late-map-other" { map[4] ^= 2; }
                        if self.fault == "late-map-rekey" {
                            map[10..].copy_from_slice(&[1, 255]);
                            self.queue(1, htc_packet(2, &map));
                        }
                        self.queue(1, htc_packet(2, &map));
                    }
                    self.queue(1, htc_packet(2, &[0x12, 0, 7, 0, 0, 0, 1, 0]));
                    if self.fault == "tx-burst" {
                        for i in 0..18 {
                            let mut pkt = [0; 20];
                            pkt[0] = 0x12;
                            pkt[2] = i;
                            pkt[6] = 1;
                            self.queue(1, htc_packet(2, &pkt));
                        }
                    }
                    let status = match self.fault {
                        "tx-drop" => 1,
                        "tx-noack" => 2,
                        "tx-late" => { for _ in 0..400 { now(); } 2 }
                        "tx-304" => { for _ in 0..304 { now(); } 2 }
                        "tx-190" if id == 0 => { for _ in 0..190 { now(); } 2 }
                        "tx-second-slow" => { for _ in 0..if id == 0 { 90 } else { 220 } { now(); } 2 }
                        "tx-lost-retry" if id == 0 => 2,
                        "tx-recover" if id < 2 => 2,
                        "tx-postpone" => 3,
                        _ => 0,
                    };
                    if self.fault != "tx-timeout" && !(self.fault == "tx-lost-retry" && id == 1) {
                        let returned = if self.fault == "tx-stale" { id.wrapping_sub(1) } else { id };
                        self.tx_status(returned, status);
                    }
                }
                _ => panic!("unexpected CE4 command"),
            }
            _ => unreachable!(),
        }
        self.registers.insert(base + REG_CURRENT_SRRI, next);
    }
}

fn enabled(dma: &Memory) -> wmi::WcnRadio {
    let mut radio = wmi::WcnRadio::new();
    radio.bind_station_pool(dma).unwrap();
    radio.service = Some(wmi::ServiceReady { abi_revision: 1186, rf_chains: 1, memory_requests: 0, max_scan_channels: 68 });
    radio.station_services.regulatory_db = true;
    radio.ready = true;
    radio
}

#[test]
fn bank_peer_tune_completion_and_removal_preserve_queued_rx_across_ce_wrap() {
    let (mut io, mut dma) = Fabric::new();
    let mut htc = endpoint();
    let mut queue = Queue::new();
    let mut device = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
    let mut radio = enabled(device.dma);
    device.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
    device.io.sent.clear();
    for _ in 0..12 {
        assert!(device.prepare(AP, 8));
        assert!(device.peer_id(7) && device.peer_id(9));
        assert!(device.submit_wmi(&[5, 0x50, 0, 0, 16, 0, 92, 0, 0, 0, 0, 0, 8, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0]));
        assert!(device.ethernet(&[2, 0, 0, 0, 0, 2, 2, 0, 0, 0, 0, 1, 0x88, 0x8e], true).is_ok());
        let mut out = [0; BUF];
        assert_eq!(device.next(&mut out), Ok(Incoming::Htt(8)));
        assert_eq!(out[..8], [0x12, 0, 7, 0, 0, 0, 1, 0]);
        assert!(device.clear(None));
        assert!(device.peers.empty());
        assert_eq!(device.io.sent, [0x4003, 0x5003, 0x400c, 0x5006, 0x5003, 0x6001, 0x5005, 0x5007, 0x6002, 0x5006]);
        device.io.sent.clear();
    }
    assert!(Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).is_err());
}

#[test]
fn transport_refuses_partial_setup_and_unsolicited_completions() {
    for fault in ["timeout", "denial", "map", "address", "status", "duplicate", "cipher", "unmap", "grant"] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        if fault == "grant" {
            io.registers.insert(ce_base(3) + REG_SR_BA_LO, BASE);
            assert!(Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).is_err());
            assert!(io.sent.is_empty());
            continue;
        }
        let mut device = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        device.set_country(&mut enabled(device.dma), *b"UZ", &[(8, 10, false)]).unwrap();
        device.io.fault = fault;
        if matches!(fault, "timeout" | "denial" | "map" | "address") {
            assert!(!device.prepare(AP, 8));
        } else {
            assert!(device.prepare(AP, 8));
            let packet = match fault {
                "status" => vec![7, 0, 1, 0, 0, 0, 0, 0],
                "duplicate" => vec![3, 0, 7, 0, 2, 0, 0, 0, 0, 2, 0, 0],
                "cipher" => vec![0x0b, 0, 7, 0],
                _ => vec![4, 0, 7, 0],
            };
            device.io.queue(1, htc_packet(2, &packet));
            assert_eq!(device.next(&mut [0; BUF]), Err(Error::Transport));
        }
        assert!(!device.clear(None));
        assert!(!device.prepare(AP, 8));
        assert!(device.failed);
    }
}

#[test]
fn country_restrictions_never_authorize_an_unconfirmed_channel() {
    for fault in ["absent", "world", "other", "service", "alpha", "passive", "radar", "denied",
        "wrong-count", "narrow", "listen", "gain", "over-limit", "other-channel", "missing", "low"] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        io.fault = fault;
        let mut radio = enabled(&dma);
        radio.station_services.regulatory_db = fault != "service";
        let mut device = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        let code = match fault { "world" => *b"00", "other" => *b"DE", _ => *b"UZ" };
        if fault != "absent" {
            let result = device.set_country(&mut radio, code, &[(8, 10, fault == "listen")]);
            if matches!(fault, "world" | "passive" | "radar" | "listen") { result.unwrap(); }
        }
        if !matches!(fault, "gain" | "over-limit" | "other-channel" | "missing" | "low") {
            assert!(device.allowed().is_empty());
        }
        assert!(!device.prepare(AP, 8));
        assert!(!device.io.sent.contains(&0x6001));
        assert!(device.io.sent.iter().filter(|&&id| id == 0x5003).count() <= 1);
    }
}

#[test]
fn idle_survey_respects_listen_only_channels_and_consumption_of_scan_done() {
    let (mut io, mut dma) = Fabric::new();
    let mut htc = endpoint();
    let mut queue = Queue::new();
    let mut radio = enabled(&dma);
    let mut device = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
    device.set_country(&mut radio, *b"00", &[(8, 17, false), (1, 15, true)]).unwrap();
    assert!(device.allowed().is_empty());
    assert_eq!(device.listening(), &[8, 1]);
    assert!(device.io.sent.is_empty());
    assert_eq!(device.rescan(&mut radio, &[6]), Err(Error::Unsupported));
    device.rescan(&mut radio, &[]).unwrap();
    assert_eq!(device.rescan(&mut radio, &[1]), Err(Error::Busy));
    assert_eq!(radio.pop_event(), Some(wmi::RadioEvent::ScanDone));
    assert_eq!(radio.pop_event(), None);
    device.set_country(&mut radio, *b"UZ", &[(8, 20, false), (1, 20, true)]).unwrap();
    assert_eq!(device.allowed(), &[8]);
    device.rescan(&mut radio, &[1]).unwrap();
    assert_eq!(radio.pop_event(), Some(wmi::RadioEvent::ScanDone));
    device.io.fault = "partial";
    assert_eq!(device.rescan(&mut radio, &[]), Err(Error::Transport));
    let trace = device.scan_check();
    assert_eq!((trace.event, trace.reason, trace.seen, trace.expected), (2, 0, 2, 3));
    assert!(!radio.ready && radio.pop_event().is_none() && device.allowed().is_empty());
}

#[test]
fn late_country_reply_cannot_enable_a_later_transmit_request() {
    let (mut io, mut dma) = Fabric::new();
    let mut htc = endpoint();
    let mut queue = Queue::new();
    let mut radio = enabled(&dma);
    let mut device = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
    let limits = [(8, 16, false)];
    device.set_country(&mut radio, *b"UZ", &limits).unwrap();
    assert_eq!(device.allowed(), &[8]);
    device.io.fault = "country-timeout";
    assert_eq!(device.set_country(&mut radio, *b"UZ", &limits), Err(Error::Timeout));
    assert!(!radio.ready && device.allowed().is_empty());
    device.io.fault = "";
    assert_eq!(device.set_country(&mut radio, *b"UZ", &limits), Err(Error::Transport));
    assert_eq!(device.io.sent, [0x3a001, 0x3a001]);
    assert!(!device.prepare(AP, 8));
}

#[test]
fn power_probe_stops_with_ack_disabled_and_never_posts_an_htt_bank_or_peer() {
    for fault in ["", "over-limit", "missing"] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut radio = enabled(&dma);
        let mut device = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        device.io.fault = fault;
        assert_eq!(device.check_power(&radio, 8, |_| panic!()), Err(Error::Refused));
        device.set_country(&mut radio, *b"UZ", &[(8, 17, false), (1, 18, true)]).unwrap();
        assert_eq!(device.check_power(&radio, 1, |_| panic!()), Err(Error::Refused));
        let result = device.check_power(&radio, 8, settle);
        let info = device.check();
        assert!(info.settling_ms.is_some());
        assert_eq!(info.status, Some(0));
        assert!(info.country_matches && info.rules_2g == 1 && info.cap_dbm == 5);
        assert_eq!(device.io.sent, [0x3a001, 0x4003, 0x5003, 0x400c, 0x5006]);
        assert!(!device.bank && !device.started && !device.up && device.ap.is_none());
        if fault.is_empty() {
            result.unwrap();
            assert_eq!((info.frequency, info.limit, info.chains), (2447, 10, 1));
            assert_eq!(device.stage(), "TPC STOPPED");
        } else {
            assert!(result.is_err() && device.allowed().is_empty());
        }
    }
}

#[test]
fn tpc_100_distinguishes_missing_table_from_empty_power_without_a_transmit_grant() {
    for (fault, reason, tag, bytes) in [
        ("no-table", Tpc::MissingRates, None, 108),
        ("empty-table", Tpc::NoPowerData, Some(17), 112),
        ("wrong-tag", Tpc::WrongTag, Some(16), 116),
    ] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut radio = enabled(&dma);
        let mut device = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        device.io.fault = fault;
        device.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
        let result = device.check_power(&radio, 8, settle);
        let info = device.check();
        assert_eq!(info.tpc, reason);
        assert!(info.stopped && device.allowed().is_empty());
        assert_eq!((info.limit, info.rates, info.chains), (0, 0, 0));
        assert_eq!((info.frequency, info.mode, info.tpc_length), (2447, 1, 100));
        assert_eq!((info.packet_bytes, info.rate_tag, info.pdev), (bytes, tag, Some(0)));
        assert_eq!(result, Err(if tag == Some(17) { Error::Refused } else { Error::Transport }));
        if reason == Tpc::WrongTag {
            assert_eq!(device.io.sent, [0x3a001, 0x4003, 0x5003, 0x400c, 0x5006]);
            assert_eq!(info.stats, PowerStats::Skipped);
        } else {
            assert_eq!(device.io.sent, [0x3a001, 0x4003, 0x5003, 0x400c, 0x16001, 0x5006]);
            assert_eq!(info.stats, PowerStats::HalfDbm(10));
        }
        let line = std::format!("[WCN_WIFI] W8: {} {:?} {:?}\n", device.stage(), result, info);
        assert!(line.len() <= 256);
        assert!(!device.prepare(AP, 8));
    }
}

#[test]
fn pdev_statistic_after_empty_tpc_can_never_complete_a_join() {
    for (fault, expected) in [
        ("stats-timeout", PowerStats::Timeout), ("stats-empty", PowerStats::Empty),
        ("stats-other", PowerStats::Mask), ("stats-pdev", PowerStats::Other),
        ("stats-short", PowerStats::BadReply), ("stats-incomplete", PowerStats::Partial),
        ("stats-tail", PowerStats::Trailer), ("stats-over", PowerStats::HalfDbm(42)),
        ("stats-ok", PowerStats::HalfDbm(10)),
    ] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut radio = enabled(&dma);
        radio.tpc_services = Some(3);
        let mut device = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        device.io.fault = fault;
        device.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
        let result = device.check_power(&radio, 8, settle);
        assert_eq!(result, Err(Error::Transport));
        let info = device.check();
        assert!(info.stopped && !device.bank && device.ap.is_none());
        assert_eq!((info.tpc, info.stats), (Tpc::MissingRates, expected));
        assert_eq!((info.start_tx_streams, info.tpc_services), (Some(1), Some(3)));
        assert_eq!(info.start_max_dbm, (fault != "stats-empty").then_some(5));
        let line = std::format!("[WCN_WIFI] W8: {} {:?} {:?}\n", device.stage(), result, info);
        assert!(line.len() <= 256, "{line}");
        assert!(!device.prepare(AP, 8));
        assert_eq!(device.io.sent, [0x3a001, 0x4003, 0x5003, 0x400c, 0x16001, 0x5006]);
    }
}

#[test]
fn no_statistics_fallback_on_the_association_path() {
    let (mut io, mut dma) = Fabric::new();
    let mut htc = endpoint();
    let mut queue = Queue::new();
    let mut radio = enabled(&dma);
    let mut device = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
    device.io.fault = "no-table";
    device.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
    assert!(!device.prepare(AP, 8));
    assert_eq!(device.check().stats, PowerStats::Skipped);
    assert_eq!(device.io.sent, [0x3a001, 0x4003, 0x5003, 0x400c, 0x5006]);
}

#[test]
fn tpc_services_require_a_complete_and_correctly_based_segment() {
    for (base, first, second, expected) in [
        (128u32, 1u32, 0u32, Some(1)), (128, 0, 1 << 27, Some(2)),
        (128, 1, 1 << 27, Some(3)), (128, 2, 1 << 26, Some(0)), (256, 1, 1 << 27, None),
    ] {
        let mut radio = wmi::WcnRadio::new();
        let mut event = [0; 28];
        let mut body = [0; 20];
        body[..4].copy_from_slice(&base.to_le_bytes());
        body[12..16].copy_from_slice(&first.to_le_bytes());
        body[16..20].copy_from_slice(&second.to_le_bytes());
        WmiWriter::new(&mut event, 3).unwrap().tlv(559, &body).unwrap();
        assert!(radio.on_wmi_event(&event[..27]).is_err());
        assert_eq!(radio.tpc_services, None);
        radio.on_wmi_event(&event).unwrap();
        assert_eq!(radio.tpc_services, expected);
        assert!(!radio.ready && !radio.station_services.regulatory_db);
    }
}

#[test]
fn w8b_zero_tail_triggers_only_passive_statistics_and_always_stops() {
    for (fault, active, expected) in [
        ("w8b", false, PowerStats::HalfDbm(10)),
        ("w8b-timeout", false, PowerStats::Timeout),
        ("w8b", true, PowerStats::Skipped),
    ] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut radio = enabled(&dma);
        radio.tpc_services = Some(0);
        let mut device = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        device.io.fault = fault;
        device.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
        if active {
            assert!(!device.prepare(AP, 8));
            assert_eq!(device.io.sent, [0x3a001, 0x4003, 0x5003, 0x400c, 0x5006]);
        } else {
            assert_eq!(device.check_power(&radio, 8, settle), Err(Error::Transport));
            assert_eq!(device.io.sent, [0x3a001, 0x4003, 0x5003, 0x400c, 0x16001, 0x5006]);
            assert!(!device.bank);
        }
        let info = device.check();
        assert!(info.stopped && device.allowed().is_empty());
        assert_eq!((info.packet_bytes, info.tpc_length, info.rate_tag, info.rate_bytes), (112, 100, Some(0), 0));
        assert_eq!((info.tpc, info.stats), (Tpc::ZeroTail, expected));
        assert_eq!(info.settling_ms.is_some(), !active);
        assert_eq!((info.start_tx_streams, info.start_max_dbm), (Some(0), Some(5)));
        assert_eq!((info.chains, info.rates, info.limit), (0, 0, 0));
        assert!(!device.started && device.ap.is_none() && !device.prepare(AP, 8));
    }
}

#[test]
fn start_and_tpc_report_their_own_device_ids_without_changing_the_commands() {
    for (fault, id) in [("w8b-pdev", Some(1)), ("w8b", Some(0)), ("no-table", None)] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut radio = enabled(&dma);
        let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        dev.io.fault = fault;
        dev.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
        assert_eq!(dev.check_power(&radio, 8, settle), Err(Error::Transport));
        let info = dev.check();
        assert_eq!((info.start_pdev, info.pdev), (id, Some(0)));
        assert!(info.stopped && !dev.started && dev.allowed().is_empty());
        assert_eq!(dev.io.sent, [0x3a001, 0x4003, 0x5003, 0x400c, 0x16001, 0x5006]);
    }
}

#[test]
fn passive_wait_records_elapsed_time_once_after_start_even_on_zero_tail() {
    use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    static MS: AtomicUsize = AtomicUsize::new(0);
    fn clock() -> usize { MS.fetch_add(1, Relaxed) }
    fn delay(ms: usize) {
        assert_eq!(ms, 120);
        MS.fetch_add(ms + 2, Relaxed);
    }
    let (mut io, mut dma) = Fabric::new();
    let mut htc = endpoint();
    let mut queue = Queue::new();
    let mut radio = enabled(&dma);
    let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, clock, 63, 4).unwrap();
    dev.io.fault = "w8b";
    dev.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
    assert_eq!(dev.check_power(&radio, 8, delay), Err(Error::Transport));
    assert_eq!(dev.check().settling_ms, Some(123));
    assert_eq!(dev.check().tpc, Tpc::ZeroTail);
    assert!(dev.check().stopped && dev.allowed().is_empty());
    assert_eq!(dev.io.sent, [0x3a001, 0x4003, 0x5003, 0x400c, 0x16001, 0x5006]);
}

#[test]
fn refused_start_never_waits_or_requests_power() {
    let (mut io, mut dma) = Fabric::new();
    let mut htc = endpoint();
    let mut queue = Queue::new();
    let mut radio = enabled(&dma);
    let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
    dev.io.fault = "denial";
    dev.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
    assert!(dev.check_power(&radio, 8, |_| panic!()).is_err());
    assert_eq!(dev.check().settling_ms, None);
    assert_eq!(dev.io.sent, [0x3a001, 0x4003, 0x5003]);
}

#[test]
fn one_passive_rate_query_after_the_measured_zero_tail_cannot_unlock_transmission() {
    use RateReport::*;
    let raw = Raw { maximum: 10, minimum: 2 };
    for (fault, expected) in [
        ("w8b", WrongPdev(0)), ("w8b-first-empty", raw), ("w8b-late", Timeout), ("w8b-short", Malformed), ("w8b-wrong-id", WrongPdev(2)),
        ("w8b-first", raw), ("w8b-first-late", raw),
        ("w8b-first-soc", raw), ("w8b-first-no-id", raw),
        ("w8b-no-stop", raw), ("w8b-no-mask", Skipped), ("w8b-pdev", Skipped), ("w8b-timeout", Skipped),
    ] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut radio = enabled(&dma);
        let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        dev.io.fault = fault;
        assert_eq!(dev.check_rate(&radio, settle), Err(Error::Refused));
        assert!(dev.io.sent.is_empty());
        dev.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
        let result = dev.check_rate(&radio, settle);
        let stopped = fault != "w8b-no-stop";
        assert_eq!(result, Err(if stopped { Error::Transport } else { Error::Timeout }), "{fault}");
        let state = dev.check();
        assert!(state.list_submitted);
        assert_eq!((state.tpc, state.ofdm6, state.stopped), (Tpc::ZeroTail, expected, stopped), "{fault}");
        assert!(!dev.bank && !dev.started && dev.ap.is_none() && dev.allowed().is_empty());
        assert!(!dev.prepare(AP, 8));
        use policy::FirstTable;
        let table = match fault {
            "w8b-first-late" => FirstTable::Timeout,
            "w8b-first-empty" => FirstTable::Reply {
                id: Some(1), shape: Tpc::ZeroTail, mhz: 2447, limit: 0, rates: 0, bytes: 0,
            },
            "w8b-first" | "w8b-first-soc" | "w8b-first-no-id" | "w8b-no-stop" => FirstTable::Reply {
                id: match fault { "w8b-first" | "w8b-no-stop" => Some(1), "w8b-first-soc" => Some(0), _ => None },
                shape: if matches!(fault, "w8b-first" | "w8b-no-stop") { Tpc::Confirmed } else { Tpc::WrongPdev },
                mhz: 2447, limit: 10, rates: 12, bytes: 12,
            },
            _ => FirstTable::Skipped,
        };
        assert_eq!(state.first_table, table);
        if expected == Skipped {
            assert_eq!(dev.io.sent, [0x3a001, 0x4003, 0x3003, 0x5003, 0x400c, 0x16001, 0x5006]);
        } else if expected == raw {
            assert_eq!(dev.io.sent, [0x3a001, 0x4003, 0x3003, 0x5003, 0x400c, 0x16001, 0x401b, 0x400c, 0x5006]);
        } else {
            assert_eq!(dev.io.sent, [0x3a001, 0x4003, 0x3003, 0x5003, 0x400c, 0x16001, 0x401b, 0x5006]);
        }
    }
}

#[test]
fn refreshed_list_is_passive_and_uses_the_approved_cap_for_the_single_bench_channel() {
    let mut cmd = [0xff; 44];
    let mut start = [0xff; 112];
    for cap in 0..=u8::MAX {
        if !(1..=5).contains(&cap) {
            assert!(wmi::passive_power_list(8, cap, &mut cmd).is_err());
            continue;
        }
        assert_eq!(wmi::passive_power_list(8, cap, &mut cmd), Ok(44));
        assert_eq!(wmi::station_start(8, false, cap, &mut start), Ok(112));
        assert_eq!(&cmd[16..], &start[80..108]);
        assert_eq!(&cmd[32..36], &0x281u32.to_le_bytes());
        assert_eq!(&cmd[36..], &[0, 2 * cap, 2 * cap, 0, 0, cap, 0, 0]);
        assert_eq!(&start[76..80], &1u32.to_le_bytes());
    }
    for ch in 0..=u8::MAX {
        if ch != 8 { assert!(wmi::passive_power_list(ch, 1, &mut cmd).is_err()); }
    }
    assert!(wmi::passive_power_list(8, 1, &mut cmd[..43]).is_err());
    assert_eq!(wmi::passive_channels(&[8], &mut cmd), Ok(44));
    assert_eq!(cmd[36..], [0; 8]);
}

#[test]
fn passive_lower_request_cross_checks_the_start_and_stats_before_sampling_a_rate() {
    for (fault, start, stat) in [
        ("w8b-first-empty-low", 2, 4), ("w8b-low-stale", 2, 10), ("w8b-low-start", 5, 4),
    ] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut radio = enabled(&dma);
        let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        dev.io.fault = fault;
        dev.set_country(&mut radio, *b"UZ", &[(8, 2, false)]).unwrap();
        assert_eq!(dev.check_rate(&radio, settle), Err(Error::Transport));
        let state = dev.check();
        assert!(state.list_submitted && state.stopped);
        assert_eq!((state.cap_dbm, state.start_max_dbm, state.stats), (2, Some(start), PowerStats::HalfDbm(stat)));
        assert_eq!(state.tpc, Tpc::ZeroTail);
        if start == 2 && stat == 4 {
            assert_eq!(state.ofdm6, RateReport::Raw { maximum: 0, minimum: 0 });
            assert!(matches!(state.first_table, policy::FirstTable::Reply { shape: Tpc::ZeroTail, .. }));
            assert_eq!(dev.io.sent, [0x3a001, 0x4003, 0x3003, 0x5003, 0x400c, 0x16001, 0x401b, 0x400c, 0x5006]);
        } else {
            assert_eq!(state.ofdm6, RateReport::Skipped);
            assert_eq!(dev.io.sent, [0x3a001, 0x4003, 0x3003, 0x5003, 0x400c, 0x16001, 0x5006]);
        }
        assert!(!dev.bank && !dev.started && dev.ap.is_none() && dev.allowed().is_empty());
        assert!(!dev.prepare(AP, 8));
    }
}

#[test]
fn passive_vdev_get_is_correlated_bounded_and_never_grants_transmit() {
    use VdevPower::*;
    for (fault, dbm, submitted, report) in [
        ("w8b-vdev-low", 2, Some(2), HalfDbm(4)),
        ("w8b-vdev", 5, Some(5), HalfDbm(10)),
        ("w8b-vdev-high", 5, Some(5), HalfDbm(30)),
        ("w8b-vdev-short", 5, Some(5), Malformed),
        ("w8b-vdev-tag", 5, Some(5), Malformed),
        ("w8b-vdev-extra", 5, Some(5), Malformed),
        ("w8b-vdev-id", 5, Some(5), WrongVdev),
        ("w8b-vdev-late", 5, Some(5), Timeout),
        ("w8b-low-start", 2, None, Skipped),
        ("w8b-no-mask", 5, None, Skipped),
        ("w8b-pdev", 5, None, Skipped),
        ("w8b-low-stale", 2, Some(2), Skipped),
        ("w8b-no-stop", 5, Some(5), HalfDbm(10)),
    ] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut radio = enabled(&dma);
        let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        dev.io.fault = fault;
        assert_eq!(dev.check_vdev(&radio, settle), Err(Error::Refused));
        dev.set_country(&mut radio, *b"UZ", &[(8, 3, false)]).unwrap();
        assert_eq!(dev.check_vdev(&radio, settle), Err(Error::Refused));
        assert_eq!(dev.io.sent, [0x3a001]);
        dev.io.sent.clear();
        dev.set_country(&mut radio, *b"UZ", &[(8, dbm, false)]).unwrap();
        assert!(dev.check_vdev(&radio, settle).is_err());
        let state = dev.check();
        assert_eq!((state.vdev_limit_raw, state.vdev_power), (submitted, report), "{fault}");
        assert_eq!(state.tpc, Tpc::ZeroTail);
        assert_eq!(state.ofdm6, RateReport::Skipped);
        assert_eq!(state.stopped, fault != "w8b-no-stop");
        let mut expected = vec![0x3a001, 0x4003, 0x3003, 0x5003];
        if submitted.is_some() { expected.push(0x5008); }
        expected.extend([0x400c, 0x16001]);
        if report != Skipped { expected.push(0x501e); }
        expected.push(0x5006);
        assert_eq!(dev.io.sent, expected, "{fault}");
        assert!(!dev.bank && !dev.started && dev.ap.is_none() && dev.allowed().is_empty());
        assert!(!dev.prepare(AP, 8));
    }
}

#[test]
fn pdev_step_only_lowers_one_limit_after_a_matching_passive_baseline() {
    use PowerStats::*;
    for (fault, before, after) in [
        ("w8b-step", HalfDbm(10), HalfDbm(4)),
        ("w8b-step-unchanged", HalfDbm(10), HalfDbm(10)),
        ("w8b-step-high", HalfDbm(10), HalfDbm(12)),
        ("w8b-step-late", HalfDbm(10), Timeout),
        ("w8b-step-stop", HalfDbm(10), HalfDbm(4)),
        ("w8b-step-first", HalfDbm(4), Skipped),
        ("w8b-pdev", HalfDbm(10), Skipped),
        ("w8b-no-mask", HalfDbm(10), Skipped),
        ("w8b-timeout", Timeout, Skipped),
    ] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut radio = enabled(&dma);
        let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        dev.io.fault = fault;
        assert_eq!(dev.check_pdev_step(&radio, settle), Err(Error::Refused));
        dev.set_country(&mut radio, *b"UZ", &[(8, 2, false)]).unwrap();
        assert_eq!(dev.check_pdev_step(&radio, settle), Err(Error::Refused));
        assert_eq!(dev.io.sent, [0x3a001]);
        dev.io.sent.clear();
        dev.set_country(&mut radio, *b"UZ", &[(8, 5, false)]).unwrap();
        assert!(dev.check_pdev_step(&radio, settle).is_err());
        let state = dev.check();
        assert_eq!((state.stats, state.lower_stats), (before, after), "{fault}");
        assert_eq!(state.stats_len, if before == Timeout { 0 } else { 256 });
        assert_eq!(state.lower_stats_len, if matches!(after, HalfDbm(_)) { 256 } else { 0 });
        assert_eq!(state.stopped, fault != "w8b-step-stop");
        let mut expected = vec![0x3a001, 0x4003, 0x3003, 0x5003, 0x400c, 0x16001];
        if after != Skipped { expected.extend([0x4003, 0x16001]); }
        expected.push(0x5006);
        assert_eq!(dev.io.sent, expected, "{fault}");
        assert!(!dev.bank && !dev.started && dev.ap.is_none() && dev.allowed().is_empty());
        assert!(!dev.prepare(AP, 8));
    }
}

#[test]
fn vdev_step_never_raises_power_restarts_the_channel_or_enables_a_peer() {
    use PowerStats::*;
    for (fault, first, last, raw) in [
        ("w8b-vstep-half", HalfDbm(4), HalfDbm(2), Some(2)),
        ("w8b-vstep-dbm", HalfDbm(8), HalfDbm(4), Some(2)),
        ("w8b-vstep-same", HalfDbm(10), HalfDbm(10), Some(2)),
        ("w8b-vstep-over", HalfDbm(12), Skipped, Some(4)),
        ("w8b-vstep-gap", HalfDbm(6), Skipped, Some(4)),
        ("w8b-vstep-changed", HalfDbm(10), Skipped, Some(4)),
        ("w8b-vstep-short", BadReply, Skipped, Some(4)),
        ("w8b-vstep-late", Timeout, Skipped, Some(4)),
        ("w8b-vstep-last", HalfDbm(10), Timeout, Some(2)),
        ("w8b-no-mask", Skipped, Skipped, None),
        ("w8b-step-first", Skipped, Skipped, None),
        ("w8b-no-stop", HalfDbm(10), HalfDbm(10), Some(2)),
    ] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut radio = enabled(&dma);
        let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        dev.io.fault = fault;
        assert_eq!(dev.check_vdev_step(&radio, settle), Err(Error::Refused));
        dev.set_country(&mut radio, *b"UZ", &[(8, 2, false)]).unwrap();
        assert_eq!(dev.check_vdev_step(&radio, settle), Err(Error::Refused));
        assert_eq!(dev.io.sent, [0x3a001]);
        dev.io.sent.clear();
        dev.set_country(&mut radio, *b"UZ", &[(8, 5, false)]).unwrap();
        assert!(dev.check_vdev_step(&radio, settle).is_err());
        let state = dev.check();
        assert_eq!((state.lower_stats, state.final_stats, state.vdev_limit_raw), (first, last, raw), "{fault}");
        assert_eq!(state.stopped, fault != "w8b-no-stop");
        let mut expected = vec![0x3a001, 0x4003, 0x3003, 0x5003, 0x400c, 0x16001];
        if raw.is_some() { expected.extend([0x5008, 0x16001]); }
        if raw == Some(2) { expected.extend([0x5008, 0x16001]); }
        expected.push(0x5006);
        assert_eq!(dev.io.sent, expected, "{fault}");
        assert!(!dev.bank && !dev.started && dev.ap.is_none() && dev.allowed().is_empty());
        assert!(!dev.prepare(AP, 8));
    }
}

#[test]
fn isolated_comparison_requires_two_reports_and_never_retries_or_joins() {
    for (fault, attempts, done) in [
        ("w8b-air", 144, 144), ("w8b-air-id", 2, 1), ("w8b-air-error", 2, 1), ("w8b-air-timeout", 2, 1),
        ("w8b-air-size", 0, 0), ("w8b-air-start", 0, 0), ("w8b-air-stale", 72, 72), ("w8b-air-stop", 72, 72),
        ("w8b-air-mac", 0, 0), ("w8b-air-htt", 0, 0), ("passive", 0, 0), ("low", 0, 0),
    ] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut radio = enabled(&dma);
        radio.station_services.management_wmi = true;
        if fault != "w8b-air-mac" { radio.mac = 0x0200_0000_0001; }
        if fault != "w8b-air-htt" { radio.htt_version = (3, 109); }
        io.fault = fault;
        let dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        let mut reports = vec![];
        let mut last = Completion::NotSent;
        let result = dev.compare_uz(&mut radio, |ms| assert!(matches!(ms, 60..=96 | 120)),
            |cap, submitted, completed, status| {
                last = status.completion;
                reports.push((cap, submitted, completed, status.stopped));
            });
        match fault {
            "w8b-air-timeout" => assert_eq!(last, Completion::Wait),
            "w8b-air-error" => assert!(matches!(last, Completion::Report { descriptor: 1, status: 1, .. })),
            "w8b-air-id" => assert!(matches!(last, Completion::Report { descriptor: 0, status: 0, .. })),
            "w8b-air-size" | "w8b-air-start" => assert_eq!(last, Completion::NotSent),
            _ => {}
        }
        assert_eq!(result.is_ok(), fault == "w8b-air", "{fault}");
        assert_eq!(io.sent.iter().filter(|&&x| x == wmi::WMI_MGMT_TX_SEND_CMDID).count(), attempts, "{fault}");
        assert_eq!(reports.iter().map(|r| usize::from(r.2)).sum::<usize>(), done, "{fault}");
        if result.is_ok() { assert_eq!(reports, [(5, 72, 72, true), (2, 72, 72, true)]); }
        assert!(io.sent.iter().all(|id| matches!(id, 0x3a001 | 0x4003 | 0x3003 | 0x5003 | 0x5008 | 0x16001 | 0x7008 | 0x5006)));
        assert!(Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).is_err());
    }
}

#[test]
fn comparison_ids_do_not_extend_the_station_range() {
    use crate::station::management::{encode, encode_comparison, PREFIX};
    let (_, mut dma) = Fabric::new();
    let frame = [0; 160];
    let mut cmd = [0; 40 + PREFIX];
    for id in [0, 49, 50, 71, 72, 143, 144, u32::MAX] {
        assert_eq!(encode(&mut dma, id, &frame, 36, &mut cmd).is_ok(), id < 50);
        assert_eq!(encode_comparison(&mut dma, id, &frame, 36, &mut cmd).is_ok(), id < 144);
    }
}

#[test]
fn b54_identity_is_exact_and_station_ordered() {
    fn digest(input: &[u8]) -> [u8; 32] {
        assert_eq!(input, b"MIND-POCO-B54\0\x02\0\0\0\0\x01");
        [0xb7; 32]
    }
    let pin = "b7".repeat(32);
    assert!(b54_unit(&pin, 0x0200_0000_0001, digest));
    for bad in ["", &pin[..62], &pin.to_uppercase(), &"b7".repeat(33), &"b8".repeat(32)] {
        assert!(!b54_unit(bad, 0x0200_0000_0001, digest));
    }
    for mac in [0, 0x0100_0000_0001, 1 << 48] { assert!(!b54_unit(&pin, mac, digest)); }
}

#[test]
fn b54_station_rechecks_both_starts_before_creating_a_peer() {
    for fault in ["w8b-join", "w8b-join-low", "w8b-join-start", "w8b-join-high",
                  "w8b-join-stop", "w8b-join-short", "w8b-join-channel", "w8b-join-ps-copy"] {
        let (mut io, mut dma) = Fabric::new();
        io.fault = fault;
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        let mut radio = enabled(dev.dma);
        radio.station_services.management_wmi = true;
        radio.station_services.peer_confirmation = true;
        radio.htt_version = (3, 109);
        assert!(dev.bind_b54(&radio, settle).is_err());
        radio.tpc_services = Some(0);
        dev.bind_b54(&radio, settle).unwrap();
        assert!(dev.bind_b54(&radio, settle).is_err());
        assert!(dev.allowed().is_empty());
        dev.set_country(&mut radio, *b"UZ", &[(1, 10, false), (8, 4, false)]).unwrap();
        assert!(dev.allowed().is_empty());
        dev.set_country(&mut radio, *b"UZ", &[(1, 10, false), (8, 10, true)]).unwrap();
        assert!(dev.allowed().is_empty());
        dev.io.sent.clear();
        dev.set_country(&mut radio, *b"UZ", &[(1, 10, false), (8, 10, false)]).unwrap();
        assert_eq!(dev.allowed(), &[8]);
        assert_eq!(dev.listening(), &[1, 8]);
        let ok = dev.prepare(AP, 8);
        assert_eq!(ok, fault == "w8b-join", "{fault}");
        assert_eq!(dev.io.sent.contains(&0x6001), ok, "{fault}");
        assert_eq!(dev.io.sent.contains(&0x9001), ok || fault == "w8b-join-ps-copy", "{fault}");
        assert!(!dev.io.sent.contains(&wmi::WMI_MGMT_TX_SEND_CMDID));
        if ok {
            assert_eq!(dev.io.sent, [0x3a001, 0x4003, 0x3003, 0x5003, 0x5008, 0x5008, 0x16001,
                0x400c, 0x5006, 0x5003, 0x5008, 0x5008, 0x16001, 0x9001, 0x6001]);
            assert_eq!(dev.check().tpc, Tpc::ZeroTail);
            assert_eq!(dev.check().stats, PowerStats::HalfDbm(10));
            assert!(dev.clear(None));
        } else if fault == "w8b-join-ps-copy" {
            assert!(dev.failed && dev.allowed().is_empty());
            assert_eq!(dev.io.sent.last(), Some(&0x9001));
            assert_eq!(dev.stage(), "MEASURED PS OFF");
            assert!(!dev.clear(None));
            assert!(dev.io.frames.is_empty());
        } else {
            assert!(dev.failed);
            assert_eq!(dev.io.sent.last(), Some(&0x5006));
            assert_eq!(dev.check().stopped, fault != "w8b-join-stop");
            assert!(dev.allowed().is_empty());
        }
    }
}

#[test]
fn peer_map_diagnostics_identify_rejection_without_accepting_bad_frames() {
    for (fault, detail) in [("map", "PEER"), ("map-vdev", "VDEV"), ("map-id", "RANGE"),
        ("map-tail", "PADDING"), ("map-twice", "DUPLICATE"), ("map-short", "LENGTH"), ("map-freq", "CHANNEL")] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        dev.set_country(&mut enabled(dev.dma), *b"UZ", &[(8, 10, false)]).unwrap();
        dev.io.fault = fault;
        assert!(!dev.prepare(AP, 8));
        let check = dev.map_check();
        assert_eq!(check.phase, if fault == "map-twice" { "SECOND" } else { "FIRST" });
        assert_eq!(check.maps, u16::from(fault == "map-twice"));
        assert_eq!((check.step, check.pipe, check.endpoint, check.flags), ("HTT", 1, 2, 0));
        assert_eq!(check.kind, if fault == "map-freq" { 0x15 } else { 3 });
        assert_eq!(check.detail, detail);
        assert!(dev.failed && dev.allowed().is_empty());
        assert!(!dev.io.sent.contains(&wmi::WMI_MGMT_TX_SEND_CMDID));
    }
}

fn flow_map() -> [u8; 24] {
    let mut packet = [0; 24];
    packet[..2].copy_from_slice(&[0x18, 1]);
    packet[12] = 17;
    packet[16] = 1;
    packet
}

#[test]
fn vdev_flow_budget_does_not_acknowledge_peer_creation() {
    let (mut io, mut dma) = Fabric::new();
    let mut htc = endpoint();
    let mut queue = Queue::new();
    let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
    dev.set_country(&mut enabled(dev.dma), *b"UZ", &[(8, 10, false)]).unwrap();
    dev.io.fault = "flow-first";
    assert!(dev.prepare(AP, 8));
    assert_eq!(dev.flow_pool, Some(17));
    assert!(dev.peer_id(9) && dev.peer_id(7));
    assert_eq!(dev.map_check().maps, 2);
    let mut unmap = [0; 16];
    unmap[0] = 0x19;
    unmap[12] = 17;
    assert_eq!(dev.htt_control(&unmap), Err(Error::Transport));
    assert_eq!(dev.flow_pool, Some(17));
    assert!(dev.clear(None));
    unmap[12] = 18;
    assert_eq!(dev.htt_control(&unmap), Err(Error::Transport));
    unmap[12] = 17;
    assert_eq!(dev.htt_control(&unmap), Ok(false));
    assert_eq!(dev.flow_pool, None);
    assert_eq!(dev.htt_control(&unmap), Err(Error::Transport));
}

#[test]
fn a_bad_flow_cannot_supply_a_peer_a_bank_or_more_credits() {
    let (mut io, mut dma) = Fabric::new();
    let mut htc = endpoint();
    let mut queue = Queue::new();
    let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
    let flow = flow_map();
    assert_eq!(dev.htt_control(&flow), Err(Error::Transport));
    dev.bank = true;
    for n in 0..flow.len() { assert_eq!(dev.htt_control(&flow[..n]), Err(Error::Transport)); }
    for at in [1,2,3,4,7,8,11,14,15,16,18,19,20,23] {
        let mut bad = flow;
        bad[at] ^= 1;
        assert_eq!(dev.htt_control(&bad), Err(Error::Transport));
        assert_eq!(dev.flow_pool, None);
    }
    assert_eq!(dev.htt_control(&flow), Ok(false));
    assert_eq!(dev.htt_control(&flow), Err(Error::Transport));
    assert!(dev.peers.empty());
    assert!(!dev.up && dev.io.sent.is_empty());
}

#[test]
fn measured_probe_returns_its_pool_before_the_active_start() {
    for fault in ["w8b-join-flow", "w8b-join-flow-id", "w8b-join-flow-no-stop",
                  "w8b-join-flow-data", "w8b-join-flow-no-active"] {
        let (mut io, mut dma) = Fabric::new();
        io.fault = fault;
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        let mut radio = enabled(dev.dma);
        radio.station_services.management_wmi = true;
        radio.station_services.peer_confirmation = true;
        radio.htt_version = (3, 109);
        radio.tpc_services = Some(0);
        dev.bind_b54(&radio, settle).unwrap();
        dev.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
        let ok = dev.prepare(AP, 8);
        assert_eq!(ok, fault == "w8b-join-flow", "{fault}");
        assert!(dev.map_check().passive_flow);
        assert!(!dev.io.sent.contains(&wmi::WMI_MGMT_TX_SEND_CMDID));
        if ok {
            assert_eq!(dev.flow_pool, Some(21));
            assert_eq!(dev.map_check().maps, 2);
            assert!(dev.peer_id(7) && dev.peer_id(9));
            assert!(dev.clear(None));
            assert_eq!(dev.flow_pool, None);
            assert!(dev.io.incoming[0].is_empty());
        } else if fault == "w8b-join-flow-no-active" {
            assert_eq!(dev.map_check().detail, "NO ACTIVE FLOW");
            assert!(dev.failed && dev.allowed().is_empty());
        } else {
            assert!(dev.failed && dev.allowed().is_empty());
            assert_eq!(dev.stage(), "PROBE FLOW");
            assert_eq!(dev.io.sent.last(), Some(&0x5006));
            assert_eq!(dev.channel, 0);
            assert!(dev.peers.empty());
        }
    }
}

#[test]
fn active_flow_after_stop_distinguishes_idle_data_and_wrong_release_without_reuse() {
    for fault in ["w8b-join-flow-no-stop", "w8b-join-flow-data", "w8b-join-flow-id", "w8b-join-flow-copy", "w8b-join-flow",
                  "w8b-join-flow-late-release", "w8b-join-flow-late-only", "w8b-join-flow-late-peer",
                  "w8b-join-flow-late-copy", "w8b-join-flow-late-other", "w8b-join-flow-late-stats"] {
        let (mut io, mut dma) = Fabric::new();
        io.fault = "w8b-join-flow";
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        let mut radio = enabled(dev.dma);
        radio.station_services.management_wmi = true;
        radio.station_services.peer_confirmation = true;
        radio.htt_version = (3, 109);
        radio.tpc_services = Some(0);
        dev.bind_b54(&radio, settle).unwrap();
        dev.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
        assert!(dev.prepare(AP, 8));
        assert!(dev.submit_wmi(&[5, 0x50, 0, 0, 16, 0, 92, 0, 0, 0, 0, 0, 8, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0]));
        assert_eq!(dev.flow_pool, Some(21));
        // Only change the active STOP. The passive probe returned its own pool normally.
        dev.io.fault = fault;
        let posted = dev.dma.load(wmi::POOL_SIZE);
        let cleared = dev.clear(Some(&mut radio));
        assert!(dev.check().stopped && dev.peers.empty());
        if matches!(fault, "w8b-join-flow" | "w8b-join-flow-late-release" | "w8b-join-flow-late-stats") {
            if fault != "w8b-join-flow" { assert!(dev.delete_reply.is_none() && dev.io.incoming[1].is_empty()); }
            assert!(cleared && !dev.failed && dev.flow_pool.is_none() && dev.flow_failure().is_none());
            continue;
        }
        assert!(!cleared && dev.failed && dev.allowed().is_empty());
        assert_eq!(dev.stage(), "CLEAR FLOW");
        assert_eq!(dev.flow_pool, Some(21));
        assert_eq!(dev.dma.load(wmi::POOL_SIZE), posted);
        let map = dev.map_check();
        let flow = dev.flow_failure().unwrap();
        let data = fault == "w8b-join-flow-data";
        let deleted = data || fault == "w8b-join-flow-late-only";
        let malformed = matches!(fault, "w8b-join-flow-late-peer" | "w8b-join-flow-late-other");
        assert_eq!(flow.delete_pending, !deleted);
        assert!(map.flow);
        assert_eq!(map.deferred, usize::from(data));
        assert!(dev.io.incoming[1].is_empty());
        assert_eq!(flow.ce2_copies, usize::from(deleted || malformed));
        let id = if fault == "w8b-join-flow-late-other" { 0x6008 } else { 0x6007 };
        assert_eq!(flow.last_wmi, (deleted || malformed).then_some(id));
        if malformed {
            assert_eq!((map.step, map.pipe, flow.ce2_pending), ("WMI", 2, None));
        } else if fault == "w8b-join-flow-late-copy" {
            assert_eq!((map.step, map.pipe, map.detail), ("DMA", 2, "TIMEOUT"));
            assert!(flow.elapsed_ms <= WAIT + 1 && flow.ce2_pending.is_none());
        } else if fault == "w8b-join-flow-id" {
            assert_eq!((map.step, map.detail), ("HTT", "FLOW ID"));
            assert_eq!((flow.ce1_copies, flow.last_htt, flow.ce2_pending), (1, Some(0x19), None));
        } else if fault == "w8b-join-flow-copy" {
            assert_eq!((map.step, map.pipe, map.detail), ("DMA", 1, "TIMEOUT"));
            assert_eq!((flow.ce1_copies, flow.last_htt, flow.ce2_pending), (0, None, None));
            assert_eq!(dev.io.incoming[0].len(), 1);
        } else {
            assert_eq!((map.step, map.pipe, map.detail), ("RING", 1, "TIMEOUT"));
            assert!((WAIT..=WAIT + 1).contains(&flow.elapsed_ms));
            assert_eq!((flow.ce1_copies, flow.last_htt), (usize::from(data), data.then_some(0x12)));
            assert_eq!(flow.ce2_pending, Some(false));
        }
        let commands = dev.io.sent.len();
        assert!(!dev.prepare(AP, 8));
        assert_eq!(dev.io.sent.len(), commands);
    }
}

#[test]
fn after_measured_stop_restore_passive_coverage_once_and_keep_tx_restricted() {
    let (mut io, mut dma) = Fabric::new();
    io.fault = "w8b-join-flow";
    let mut htc = endpoint();
    let mut queue = Queue::new();
    let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
    let mut radio = enabled(dev.dma);
    radio.station_services.management_wmi = true;
    radio.station_services.peer_confirmation = true;
    radio.htt_version = (3, 109);
    radio.tpc_services = Some(0);
    dev.bind_b54(&radio, settle).unwrap();
    dev.set_country(&mut radio, *b"UZ", &[(1, 10, true), (6, 10, true), (8, 10, false), (11, 10, true)]).unwrap();
    assert!(dev.prepare(AP, 8));
    assert_eq!(dev.rescan(&mut radio, &[]), Err(Error::Busy));
    assert!(dev.clear(None));
    assert_eq!(dev.rescan(&mut radio, &[13]), Err(Error::Unsupported));
    dev.rescan(&mut radio, &[]).unwrap();
    assert!(dev.io.sent.ends_with(&[0x5006, 0x3003, 0x3001]));
    assert_eq!(radio.pop_event(), Some(wmi::RadioEvent::ScanDone));
    assert_eq!(dev.scan_check().seen, 15);
    dev.rescan(&mut radio, &[6, 8]).unwrap();
    assert!(dev.io.sent.ends_with(&[0x3003, 0x3001, 0x3001]));
    assert_eq!(radio.pop_event(), Some(wmi::RadioEvent::ScanDone));
    assert_eq!(dev.allowed(), &[8]);
    assert_eq!(dev.scan_check().seen, 3);
}

#[test]
fn one_peer_can_acquire_a_late_id_during_tx_but_all_ids_must_be_released() {
    for fault in ["late-map", "late-map-other", "late-map-missing"] {
        let (mut io, mut dma) = Fabric::new();
        io.fault = fault;
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        let mut radio = enabled(dev.dma);
        dev.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
        assert!(dev.prepare(AP, 8));
        assert!(dev.submit_wmi(&[5, 0x50, 0, 0, 16, 0, 92, 0, 0, 0, 0, 0, 8, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0]));
        let sent = dev.ethernet(&[2, 0, 0, 0, 0, 2, 2, 0, 0, 0, 0, 1, 0x88, 0x8e], true);
        if fault == "late-map-other" {
            assert!(sent.is_err() && dev.failed && !dev.peer_id(2047));
            assert_eq!(dev.map_check().detail, "PEER");
            continue;
        }
        assert!(sent.is_ok() && dev.peer_id(7) && dev.peer_id(9) && dev.peer_id(2047));
        assert_eq!(dev.map_check().maps, 3);
        assert_eq!(dev.next(&mut [0; BUF]), Ok(Incoming::Htt(8)));
        assert_eq!(dev.clear(None), fault == "late-map");
        assert_eq!(dev.peers.empty(), fault == "late-map");
        assert_eq!(dev.failed, fault == "late-map-missing");
        if dev.failed {
            assert_eq!(dev.stage(), "CLEAR UNMAP");
            assert_eq!(dev.map_check().outstanding, 1);
            assert_eq!(dev.map_check().detail, "TIMEOUT");
        }
    }
}

#[test]
fn peer_id_space_is_bounded_and_no_bit_can_alias_another() {
    let mut ids = PeerIds::default();
    for id in 0..2048 {
        assert!(!ids.contains(id));
        ids.insert(id).unwrap();
        assert!(ids.insert(id).is_err());
    }
    for id in [2048, u16::MAX] {
        assert!(!ids.contains(id));
        assert!(ids.insert(id).is_err() && ids.remove(id).is_err());
    }
    for id in (0..2048).rev() {
        assert!(ids.contains(id));
        ids.remove(id).unwrap();
        assert!(ids.remove(id).is_err());
    }
    assert!(ids.empty());
}

#[test]
fn peer_delete_response_before_stop_must_match_and_cannot_replace_stop() {
    for fault in ["deleted", "deleted-peer", "deleted-vdev", "deleted-padding", "deleted-tag", "deleted-twice", "deleted-no-stop"] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        let mut radio = enabled(dev.dma);
        dev.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
        assert!(dev.prepare(AP, 8));
        dev.io.fault = fault;
        assert_eq!(dev.clear(None), fault == "deleted", "{fault}");
        assert_eq!(dev.failed, fault != "deleted", "{fault}");
        if fault == "deleted-no-stop" {
            assert_eq!(dev.stage(), "CLEAR STOP ACK");
            assert_eq!(dev.map_check().detail, "TIMEOUT");
        }
        if !dev.failed {
            assert!(dev.io.incoming[1].is_empty());
            assert!(dev.ap.is_none() && !dev.started && !dev.removing);
            assert!(dev.prepare(AP, 8));
            assert!(dev.clear(None));
        }
    }
}

#[test]
fn retry_only_confirmed_eapol_no_ack_with_new_ids_under_one_deadline() {
    for (fault, eapol, attempts, status, step, success) in [
        ("tx-recover", true, 3, Some(0), "DONE", true),
        ("tx-noack", true, 3, Some(2), "DONE", false),
        ("tx-noack", false, 1, Some(2), "DONE", false),
        ("tx-late", true, 1, Some(2), "DONE", false),
        ("tx-304", true, 1, Some(2), "DONE", false),
        ("tx-190", true, 2, Some(0), "DONE", true),
        ("tx-second-slow", true, 2, Some(2), "DONE", false),
        ("tx-lost-retry", true, 2, None, "TIMEOUT", false),
        ("tx-drop", true, 1, Some(1), "DONE", false),
        ("tx-postpone", true, 1, Some(3), "DONE", false),
        ("tx-timeout", true, 1, None, "TIMEOUT", false),
        ("tx-stale", true, 1, None, "INVALID", false),
    ] {
        let (mut io, mut dma) = Fabric::new();
        io.fault = fault;
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        let mut radio = enabled(dev.dma);
        dev.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
        assert!(dev.prepare(AP, 8));
        assert!(dev.submit_wmi(&[5, 0x50, 0, 0, 16, 0, 92, 0, 0, 0, 0, 0, 8, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0]));
        let mut frame = [2, 0, 0, 0, 0, 2, 2, 0, 0, 0, 0, 1, 0x88, 0x8e];
        if !eapol { frame[12..].copy_from_slice(&[8, 0]); }
        let result = if success { Ok(()) } else if status == Some(2) { Err(Error::NoAck) } else { Err(Error::Transport) };
        assert_eq!(dev.ethernet(&frame, eapol), result, "{fault}");
        let check = dev.tx_check();
        assert_eq!((check.attempts, check.status, check.step), (attempts, status, step), "{fault}");
        assert!(check.copied && check.elapsed <= WAIT + 1);
        assert_eq!(dev.failed, status.is_none());
        assert_eq!(check.submitted_ms > 0, attempts > 1);
        if fault == "tx-late" { assert!(check.elapsed >= 400); }
        if dev.failed {
            assert_eq!(dev.ethernet(&frame, eapol), Err(Error::Transport));
        } else {
            for _ in 0..attempts { assert_eq!(dev.next(&mut [0; BUF]), Ok(Incoming::Htt(8))); }
            assert!(dev.clear(None));
            assert_eq!(dev.tx_check().status, status);
        }
    }
}

#[test]
fn late_peer_deletion_can_be_consumed_once_during_the_next_survey() {
    for fault in ["expected", "duplicate", "wrong-ap", "no-delete"] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        let mut radio = enabled(dev.dma);
        dev.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
        if fault != "no-delete" {
            assert!(dev.prepare(AP, 8));
            assert!(dev.clear(None));
            assert_eq!(dev.delete_reply, Some(AP));
        }
        let mut body = [0; 12];
        body[4..10].copy_from_slice(&AP);
        if fault == "wrong-ap" { body[4] ^= 2; }
        dev.io.report(0x6007, 451, &body, None);
        if fault == "duplicate" { dev.io.report(0x6007, 451, &body, None); }
        let result = dev.rescan(&mut radio, &[8]);
        if fault == "expected" {
            assert_eq!(result, Ok(()));
            assert_eq!(dev.delete_reply, None);
            assert_eq!(radio.pop_event(), Some(wmi::RadioEvent::ScanDone));
            assert!(dev.prepare(AP, 8));
            assert!(dev.clear(None));
        } else {
            assert_eq!(result, Err(Error::Transport), "{fault}");
            assert!(dev.failed && !radio.ready);
        }
    }
}

const FRAME: [u8; 14] = [2, 0, 0, 0, 0, 2, 2, 0, 0, 0, 0, 1, 8, 0];

fn with_data_peer(fault: &'static str, run: impl FnOnce(&mut Device<'_, Fabric, Memory>)) {
    let (mut io, mut dma) = Fabric::new();
    let mut htc = endpoint();
    let mut queue = Queue::new();
    let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
    dev.set_country(&mut enabled(dev.dma), *b"UZ", &[(8, 10, false)]).unwrap();
    assert!(dev.prepare(AP, 8));
    assert!(dev.submit_wmi(&[5, 0x50, 0, 0, 16, 0, 92, 0, 0, 0, 0, 0, 8, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0]));
    dev.io.fault = fault;
    run(&mut dev);
}

#[test]
fn each_completed_data_status_retires_one_id_without_retry() {
    use crate::station::DataStatus::{Ack, Discard, NoAck, Postpone};
    with_data_peer("", |dev| {
        let cases = [("tx-recover", NoAck, 2), ("tx-recover", NoAck, 2), ("tx-recover", Ack, 0),
                     ("tx-drop", Discard, 1), ("tx-postpone", Postpone, 3), ("", Ack, 0)];
        for (id, (fault, expected, status)) in cases.into_iter().enumerate() {
            dev.io.fault = fault;
            assert_eq!(dev.data(&FRAME), Ok(()));
            assert_eq!(dev.io.frames[id].0, id as u16);
            assert_eq!(dev.data(&FRAME), Err(Error::Busy));
            assert_eq!(dev.next(&mut [0; BUF]), Ok(Incoming::Idle));
            assert_eq!(dev.poll_data(), Ok(None));
            assert_eq!(dev.next(&mut [0; BUF]), Ok(Incoming::Idle));
            assert_eq!(dev.poll_data(), Ok(Some(expected)), "{fault}");
            assert_eq!(dev.poll_data(), Ok(None));
            assert_eq!((dev.tx_check().attempts, dev.tx_check().status), (1, Some(status)));
            assert!(dev.tx_check().copied && !dev.failed);
            assert_eq!(dev.io.frames.len(), id + 1);
            assert_eq!(dev.next(&mut [0; BUF]), Ok(Incoming::Htt(8)));
        }
        assert!(dev.clear(None));
    });
}

#[test]
fn either_order_of_copy_and_status_keeps_the_frame_until_both_arrive() {
    for copy_first in [true, false] {
        with_data_peer("tx-held", |dev| {
            dev.data(&FRAME).unwrap();
            let (id, at) = dev.io.frames[0];
            assert_eq!(dev.poll_data(), Ok(None));
            if copy_first { dev.io.return_copy(); } else { dev.io.tx_status(id, 0); }
            assert_eq!(dev.poll_data(), Ok(None));
            assert_eq!(dev.tx_check().copied, copy_first);
            assert_eq!(dev.tx_check().status, (!copy_first).then_some(0));
            assert_eq!(dev.data(&[0x55; 14]), Err(Error::Busy));
            assert_eq!(dev.dma.load(at), 2);
            if copy_first { dev.io.tx_status(id, 0); } else { dev.io.return_copy(); }
            assert_eq!(dev.poll_data(), Ok(Some(DataStatus::Ack)));
            assert_eq!(dev.dma.load(at), 0);
            assert_eq!(dev.io.frames.len(), 1);
            assert!(dev.clear(None));
        });
    }
}

#[test]
fn control_progress_cannot_wake_the_consumer_or_retire_data_before_status() {
    for wake in [true, false] {
        with_data_peer("tx-timeout", |dev| {
            dev.data(&FRAME).unwrap();
            let (_, at) = dev.io.frames[0];
            if wake { dev.io.fault = "tx-after-stats"; }
            dev.io.report(wmi::WMI_UPDATE_STATS_EVENTID, 71, &[0; 8], None);
            assert_eq!(dev.poll_data(), Ok(None));
            assert_eq!(dev.tx_check().ce1_copies, 1);
            assert_eq!(dev.tx_check().ce2_copies, 0);
            assert_eq!(dev.poll_data(), Ok(None));
            // The UP command returns its HTC credit before the injected control event.
            assert_eq!(dev.tx_check().ce2_copies, 1);
            assert_eq!(dev.tx_check().last_wmi, None);
            assert_eq!(dev.htc.credits(1), 1);
            assert_eq!(dev.poll_data(), Ok(None));
            assert_eq!(dev.tx_check().ce2_copies, 2);
            assert_eq!(dev.tx_check().last_wmi, Some(wmi::WMI_UPDATE_STATS_EVENTID));
            assert_eq!(dev.next(&mut [0; BUF]), Ok(Incoming::Idle));
            assert_eq!(dev.data(&FRAME), Err(Error::Busy));
            assert_eq!(dev.dma.load(at), 2);
            if wake {
                assert_eq!(dev.poll_data(), Ok(Some(DataStatus::Ack)));
                assert_eq!(dev.tx_check().polls, 4);
                assert_eq!(dev.dma.load(at), 0);
                assert_eq!(dev.next(&mut [0; BUF]), Ok(Incoming::Htt(8)));
                assert_eq!(dev.next(&mut [0; BUF]), Ok(Incoming::Wmi(16)));
                assert!(dev.clear(None));
            } else {
                for _ in 0..WAIT { now(); }
                assert_eq!(dev.poll_data(), Err(Error::Transport));
                assert_eq!(dev.dma.load(at), 2);
                assert!(dev.failed && !dev.clear(None));
            }
        });
    }
}

#[test]
fn invalid_control_during_data_poison_does_not_accept_a_later_ack() {
    with_data_peer("tx-held", |dev| {
        dev.data(&FRAME).unwrap();
        let (id, at) = dev.io.frames[0];
        dev.io.return_copy();
        dev.io.report(0x6007, 451, &[0; 12], None);
        assert_eq!(dev.poll_data(), Ok(None));
        assert_eq!(dev.htc.credits(1), 1);
        assert_eq!(dev.tx_check().last_wmi, None);
        assert_eq!(dev.poll_data(), Err(Error::Transport));
        dev.io.tx_status(id, 0);
        assert!(dev.failed && dev.allowed().is_empty());
        assert_eq!(dev.poll_data(), Err(Error::Transport));
        assert_eq!(dev.dma.load(at), 2);
    });
}

#[test]
fn stale_id_or_missing_completion_leaves_dma_owned_until_reset() {
    for fault in ["tx-stale", "tx-timeout", "tx-held"] {
        with_data_peer(fault, |dev| {
            dev.data(&FRAME).unwrap();
            let (id, at) = dev.io.frames[0];
            if fault == "tx-held" { dev.io.tx_status(id, 0); }
            assert_eq!(dev.poll_data(), Ok(None));
            assert_eq!(dev.tx_check().copied, fault != "tx-held");
            if fault != "tx-stale" {
                for _ in 0..WAIT { now(); }
            }
            assert_eq!(dev.poll_data(), Err(Error::Transport), "{fault}");
            assert_eq!(dev.tx_check().step, if fault == "tx-stale" { "INVALID" } else { "TIMEOUT" });
            assert!(dev.failed && dev.allowed().is_empty());
            if fault == "tx-held" { dev.io.return_copy(); } else { dev.io.tx_status(id, 0); }
            assert_eq!(dev.poll_data(), Err(Error::Transport));
            assert_eq!(dev.data(&FRAME), Err(Error::Transport));
            assert!(!dev.clear(None));
            assert_eq!(dev.dma.load(at), 2);
            assert_eq!(dev.io.frames.len(), 1);
        });
    }
}

#[test]
fn paired_late_status_is_observed_but_cannot_complete_or_release_the_frame() {
    for response in [Some(0), Some(2), Some(4), None] {
        with_data_peer("tx-held", |dev| {
            dev.measured = Some(settle);
            dev.data(&FRAME).unwrap();
            let (id, at) = dev.io.frames[0];
            dev.io.return_copy();
            assert_eq!(dev.poll_data(), Ok(None));
            for _ in 0..WAIT { now(); }
            assert_eq!(dev.poll_data(), Ok(None));
            assert_eq!(dev.data(&FRAME), Err(Error::Busy));
            assert_eq!(dev.next(&mut [0; BUF]), Ok(Incoming::Idle));
            let expected = if let Some(status) = response {
                dev.io.tx_status(id, status);
                if status == 4 { "LATE INVALID" } else { "LATE STATUS" }
            } else {
                for _ in 0..WAIT { now(); }
                dev.io.tx_status(id, 0);
                "TIMEOUT"
            };
            assert_eq!(dev.poll_data(), Err(Error::Transport));
            let check = dev.tx_check();
            assert_eq!(check.step, expected);
            assert_eq!(check.status, response.filter(|s| *s < 4));
            assert!(check.elapsed >= WAIT);
            assert_eq!(check.elapsed >= WAIT * 2, response.is_none());
            assert!(dev.failed && dev.allowed().is_empty());
            assert_eq!(dev.data(&FRAME), Err(Error::Transport));
            assert!(!dev.clear(None));
            assert_eq!(dev.dma.load(at), 2);
            assert_eq!(dev.io.frames.len(), 1);
        });
    }
}

#[test]
fn paired_observation_needs_a_returned_copy_and_an_absent_status() {
    for status in [true, false] {
        with_data_peer("tx-held", |dev| {
            dev.measured = Some(settle);
            dev.data(&FRAME).unwrap();
            let (id, at) = dev.io.frames[0];
            if status { dev.io.tx_status(id, 0); }
            assert_eq!(dev.poll_data(), Ok(None));
            for _ in 0..WAIT { now(); }
            assert_eq!(dev.poll_data(), Err(Error::Transport));
            assert_eq!(dev.tx_check().step, "TIMEOUT");
            assert!(dev.tx_check().elapsed < WAIT * 2);
            assert_eq!(dev.dma.load(at), 2);
        });
    }
}

#[test]
fn clear_retires_data_before_down_or_fails_on_the_original_deadline() {
    for (copy, status) in [(true, true), (true, false), (false, true)] {
        with_data_peer("tx-held", |dev| {
            let start = now();
            dev.data(&FRAME).unwrap();
            let (id, at) = dev.io.frames[0];
            let commands = dev.io.sent.len();
            if copy { dev.io.return_copy(); }
            if status { dev.io.tx_status(id, 2); }
            for _ in 0..WAIT * 3 / 4 { now(); }
            if copy && status {
                assert!(dev.clear(None));
                assert_eq!(dev.io.sent[commands], wmi::WMI_VDEV_DOWN_CMDID);
                assert_eq!(dev.dma.load(at), 0);
                assert_eq!(dev.tx_check().status, Some(2));
            } else {
                assert!(!dev.clear(None));
                let elapsed = now().wrapping_sub(start);
                assert!((WAIT..WAIT + 10).contains(&elapsed), "elapsed {elapsed}");
                assert!(dev.failed && dev.tx_check().step == "TIMEOUT");
                assert_eq!(dev.io.sent.len(), commands);
                assert_eq!(dev.dma.load(at), 2);
            }
            assert_eq!(dev.io.frames.len(), 1);
        });
    }
}

#[test]
fn rekey_map_repeats_are_idempotent_only_for_the_selected_active_peer() {
    let (mut io, mut dma) = Fabric::new();
    io.fault = "late-map-rekey";
    let mut htc = endpoint();
    let mut queue = Queue::new();
    let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
    let mut radio = enabled(dev.dma);
    dev.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
    assert!(dev.prepare(AP, 8));
    assert!(dev.submit_wmi(&[5, 0x50, 0, 0, 16, 0, 92, 0, 0, 0, 0, 0, 8, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0]));
    assert!(dev.ethernet(&[2, 0, 0, 0, 0, 2, 2, 0, 0, 0, 0, 1, 0x88, 0x8e], false).is_ok());
    assert_eq!(dev.next(&mut [0; BUF]), Ok(Incoming::Htt(8)));
    let mut map = [3, 0, 255, 7, 0, 0, 0, 0, 0, 0, 255, 1];
    map[4..10].copy_from_slice(&AP);
    for _ in 0..4 { assert_eq!(dev.htt_control(&map), Ok(false)); }
    assert!(dev.peer_id(2047) && dev.peer_id(7) && dev.peer_id(9));
    for (field, value, why) in [(1, 1, "VDEV"), (3, 8, "RANGE"), (4, AP[0] ^ 2, "PEER")] {
        let mut bad = map;
        bad[field] = value;
        assert_eq!(dev.htt_control(&bad), Err(Error::Transport));
        assert_eq!(dev.map_check().detail, why);
    }
    assert_eq!(dev.htt_control(&map[..11]), Err(Error::Transport));
    dev.removing = true;
    assert_eq!(dev.htt_control(&map), Err(Error::Transport));
    dev.removing = false;
    assert_eq!(dev.map_check().maps, 3);
    assert!(dev.clear(None) && dev.peers.empty());
}

#[test]
fn deferred_fifo_wraps_headers_and_payloads_and_wipes_retired_bytes() {
    for edge in [0, 1, 2, 3, 37, BUF - 1] {
        let mut q = Queue::new();
        q.first = DEFER_CAP - 1 - edge;
        for i in 0..8 {
            let kind = if i % 2 == 0 { Incoming::Htt(BUF) } else { Incoming::Wmi(BUF) };
            q.put(kind, &[i as u8 + 1; BUF]).unwrap();
        }
        assert_eq!(q.used, DEFER_CAP);
        assert_eq!(q.put(Incoming::Htt(1), &[9]), Err(Error::Transport));
        assert_eq!(q.pop(&mut [0; BUF - 1]), Err(Error::Transport));
        for i in 0..8 {
            let mut buf = [0; BUF];
            let kind = if i % 2 == 0 { Incoming::Htt(BUF) } else { Incoming::Wmi(BUF) };
            assert_eq!(q.pop(&mut buf), Ok(kind));
            assert!(buf.iter().all(|&b| b == i as u8 + 1));
            if i == 0 { q.put(Incoming::Wmi(20), &[9; 20]).unwrap(); }
        }
        let mut buf = [0; 20];
        assert_eq!(q.pop(&mut buf), Ok(Incoming::Wmi(20)));
        assert_eq!(buf, [9; 20]);
        assert_eq!(q.pop(&mut buf), Ok(Incoming::Idle));
        assert!(q.bytes.iter().all(|&b| b == 0));
        assert_eq!((q.count, q.used), (0, 0));
        for kind in [Incoming::Idle, Incoming::Wmi(2), Incoming::Htt(0)] {
            assert_eq!(q.put(kind, &[1]), Err(Error::Transport));
        }
        assert_eq!(q.put(Incoming::Htt(BUF + 1), &[0; BUF + 1]), Err(Error::Transport));
    }
}

#[test]
fn receive_burst_during_data_send_reaches_tx_completion_and_drains_in_order() {
    with_data_peer("tx-burst", |dev| {
        let mut buf = [0; BUF];
        dev.data(&FRAME).unwrap();
        for count in 1..=19 {
            assert_eq!(dev.poll_data(), Ok(None));
            assert_eq!(dev.next(&mut buf), Ok(Incoming::Idle));
            assert_eq!(dev.queue.count, count);
        }
        assert_eq!(dev.poll_data(), Ok(Some(DataStatus::Ack)));
        assert_eq!((dev.tx_check().deferred, dev.tx_check().status), (19, Some(0)));
        assert_eq!(dev.data(&FRAME), Err(Error::Busy));
        assert_eq!(dev.next(&mut buf), Ok(Incoming::Htt(8)));
        for i in 0..18 {
            if i == 10 {
                assert_eq!(dev.queue.count, 8);
                assert_eq!(dev.data(&FRAME), Err(Error::Busy));
            }
            if i == 11 {
                assert_eq!(dev.queue.count, 7);
                dev.io.fault = "";
                dev.data(&FRAME).unwrap();
                assert_eq!(dev.poll_data(), Ok(None));
                assert_eq!(dev.next(&mut buf), Ok(Incoming::Idle));
                assert_eq!(dev.poll_data(), Ok(Some(DataStatus::Ack)));
            }
            assert_eq!(dev.next(&mut buf), Ok(Incoming::Htt(20)));
            assert_eq!(buf[2], i);
        }
        assert_eq!(dev.next(&mut buf), Ok(Incoming::Htt(8)));
        assert_eq!(dev.io.frames.len(), 2);
        assert!(!dev.failed && dev.queue.used == 0 && dev.clear(None));
    });
}

#[test]
fn management_disconnect_retires_only_a_complete_non_aliasing_queue_after_stop() {
    use wmi::{rx_ring::RX_BASE, POOL_SIZE};
    for fault in ["clean", "duplicate", "incomplete", "index", "foreign", "active-batch", "missing-stop"] {
        let (mut io, mut dma) = Fabric::new();
        let mut htc = endpoint();
        let mut queue = Queue::new();
        let mut dev = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
        let mut radio = enabled(dev.dma);
        dev.set_country(&mut radio, *b"UZ", &[(8, 10, false)]).unwrap();
        assert!(dev.prepare(AP, 8));
        assert!(dev.submit_wmi(&[5, 0x50, 0, 0, 16, 0, 92, 0, 0, 0, 0, 0, 8, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0]));
        let posted = if fault == "index" { 3 } else { 127 };
        dev.dma.store(POOL_SIZE, posted);
        for i in 0..2 {
            let slot = if fault == "duplicate" { 0 } else { i };
            let at = RX_BASE + slot * BUF;
            let mut pkt = vec![0x12, 0, 7, 0, 0, 0, 1, 0];
            let offset = if fault == "foreign" && i == 1 { 4 } else { at };
            pkt.extend_from_slice(&(u64::from(BASE) + offset as u64).to_le_bytes());
            pkt.extend_from_slice(&48u32.to_le_bytes());
            if fault != "incomplete" || i == 0 { dev.dma.store(at + 4, 1 << 31); }
            dev.dma.store(at + 128, 0xabcd);
            dev.io.queue(1, htc_packet(2, &pkt));
        }
        if fault == "missing-stop" { dev.io.fault = "deleted-no-stop"; }
        let ok = dev.clear((fault != "active-batch").then_some(&mut radio));
        assert_eq!(ok, fault == "clean", "{fault}");
        assert_eq!(dev.failed, !ok);
        if ok {
            assert_eq!(dev.stage(), "CLEARED");
            assert_eq!(dev.dma.load(POOL_SIZE), 1);
            assert_eq!(radio.posted_rx, 1);
            for i in 0..2 {
                let at = RX_BASE + i * BUF;
                assert_eq!(dev.dma.load(POOL_SIZE + 1024 + ((127 + i) % 128) * 8), BASE + at as u32);
                assert_eq!(dev.dma.load(at + 4), 0);
                assert_eq!(dev.dma.load(at + 128), 0);
            }
            assert!(dev.queue.count == 0 && dev.prepare(AP, 8));
        } else {
            assert_eq!(dev.stage(), if fault == "missing-stop" { "CLEAR STOP ACK" } else { "CLEAR RX" });
            assert_eq!(dev.dma.load(POOL_SIZE), posted);
            assert_eq!(radio.posted_rx, 127);
            assert_eq!(dev.dma.load(RX_BASE + 4), 1 << 31);
            assert_eq!(dev.dma.load(RX_BASE + 128), 0xabcd);
            assert!(!dev.prepare(AP, 8));
        }
    }
}
