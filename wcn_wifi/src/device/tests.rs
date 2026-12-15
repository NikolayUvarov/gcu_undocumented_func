//! Synthetic CE hardware. Only host-written descriptors select the address for a simulated copy.
extern crate std;
use super::*;
use crate::ce::{REG_DR_SIZE, REG_SR_SIZE};
use std::{cell::RefCell, collections::{BTreeMap, VecDeque}, rc::Rc, vec, vec::Vec};

const BASE: u32 = 0xb700_0000;
const AP: [u8; 6] = [2, 0, 0, 0, 0, 2];
const CREDIT: [u8; 16] = [0, 2, 8, 0, 8, 0, 0, 0, 1, 4, 0, 0, 1, 1, 0, 0];
fn now() -> usize {
    use core::sync::atomic::{AtomicUsize, Ordering};
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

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
        (Self { ram: Memory(ram.0.clone()), registers, incoming: Default::default(), sent: vec![], fault: "" }, ram)
    }

    fn queue(&mut self, pipe: usize, packet: Vec<u8>) {
        let producer = ce_base(pipe) + REG_SR_WR_INDEX;
        let size = if pipe == 1 { 32 } else { 64 };
        self.registers.insert(producer, (self.read32(producer) + 1) % size);
        self.incoming[pipe - 1].push_back(packet);
    }

    fn command(&mut self, addr: usize) {
        let command = self.ram.load(addr + 8);
        self.sent.push(command);
        self.queue(2, CREDIT.to_vec());
        match command {
            0x5003 => {
                assert_eq!(self.ram.load(addr + 8 + 76), 0);
                assert_eq!(self.ram.load(addr + 8 + 96), 0x201);
                let mut reply = vec![1, 0x50, 0, 0, 16, 0, 40, 0];
                reply.extend_from_slice(&[0; 16]);
                if self.fault == "denial" { reply[20] = 1; }
                self.queue(2, htc_packet(1, &reply));
            }
            0x6001 => {
                for id in [9, 7] {
                    let mut map = vec![3, 0, id, 0];
                    map.extend_from_slice(&AP);
                    map.extend_from_slice(&[0; 2]);
                    if self.fault == "map" { map[8] ^= 1; }
                    self.queue(1, htc_packet(2, &map));
                }
            }
            0x6002 => {
                for id in [7, 9] { self.queue(1, htc_packet(2, &[4, 0, id, 0])); }
            }
            0x5006 => self.queue(2, htc_packet(1, &[2, 0x50, 0, 0, 4, 0, 41, 0, 0, 0, 0, 0])),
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
        if self.fault == "timeout" { return; }
        match pipe {
            1 | 2 => {
                let msg = self.incoming[pipe - 1].pop_front().unwrap();
                for (i, word) in msg.chunks_exact(4).enumerate() {
                    self.ram.store(addr + i * 4, u32::from_le_bytes(word.try_into().unwrap()));
                }
                if self.fault == "address" { self.ram.store(desc, BASE); }
                self.ram.store(desc + 8, msg.len() as u32);
                self.registers.insert(base + REG_CURRENT_DRRI, next);
            }
            3 => self.command(addr),
            4 => match self.ram.load(addr + 8) as u8 {
                6 => {}
                1 => {
                    let id = (self.ram.load(addr + 12) >> 16) as u8;
                    self.queue(1, htc_packet(2, &[0x12, 0, 7, 0, 0, 0, 1, 0]));
                    self.queue(1, htc_packet(2, &[7, 0, 1, 0, id, 0, 0, 0]));
                }
                _ => panic!("unexpected CE4 command"),
            }
            _ => unreachable!(),
        }
        self.registers.insert(base + REG_CURRENT_SRRI, next);
    }
}

#[test]
fn bank_peer_tune_completion_and_removal_preserve_queued_rx_across_ce_wrap() {
    let (mut io, mut dma) = Fabric::new();
    let mut htc = endpoint();
    let mut queue = Queue::new();
    let mut device = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
    for _ in 0..12 {
        assert!(device.prepare(AP, 8));
        assert!(device.peer_id(7) && device.peer_id(9));
        assert!(device.submit_wmi(&[5, 0x50, 0, 0, 16, 0, 92, 0, 0, 0, 0, 0, 8, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0]));
        assert!(device.ethernet(&[2, 0, 0, 0, 0, 2, 2, 0, 0, 0, 0, 1, 0x88, 0x8e], true));
        let mut out = [0; BUF];
        assert_eq!(device.next(&mut out), Ok(Incoming::Htt(8)));
        assert_eq!(out[..8], [0x12, 0, 7, 0, 0, 0, 1, 0]);
        assert!(device.clear());
        assert_eq!(device.peers, [None; 2]);
        assert_eq!(device.io.sent, [0x5003, 0x6001, 0x5005, 0x5007, 0x6002, 0x5006]);
        device.io.sent.clear();
    }
    assert!(Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).is_err());
}

#[test]
fn transport_refuses_partial_setup_and_unsolicited_completions() {
    for fault in ["timeout", "denial", "map", "address", "status", "duplicate", "cipher", "unmap", "grant"] {
        let (mut io, mut dma) = Fabric::new();
        io.fault = fault;
        let mut htc = endpoint();
        let mut queue = Queue::new();
        if fault == "grant" {
            io.registers.insert(ce_base(3) + REG_SR_BA_LO, BASE);
            assert!(Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).is_err());
            assert!(io.sent.is_empty());
            continue;
        }
        let mut device = Device::take(&mut io, &mut dma, &mut htc, &mut queue, now, 63, 4).unwrap();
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
        assert!(!device.clear());
        assert!(!device.prepare(AP, 8));
        assert!(device.failed);
    }
}
