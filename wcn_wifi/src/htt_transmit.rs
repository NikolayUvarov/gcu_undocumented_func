//! JR510 HTT 3.109 (100005-MOB-0057). One Ethernet MSDU at a time, including the station's EAPOL replies.
//! The CE4 copy and HTT TX_COMPL_IND are separate. Never reuse an outstanding buffer after a timeout.
use crate::ce::{ce_base, CeBus, REG_CURRENT_SRRI, REG_SR_BA_HI, REG_SR_BA_LO, REG_SR_SIZE, REG_SR_WR_INDEX};
use crate::wmi_htt::{Pool, HTT_T2H_TX_COMPL_IND, MAX_ETH_FRAME, MIN_ETH_FRAME, SURVEY_POOL_SIZE};

const CE: usize = ce_base(4);
const RING: usize = 2048;
const SLOTS: u32 = 32;
const START: u32 = 2; // CE4 version request and RX ring setup already consumed.
const BANK: usize = 54 * 1024;
const COUNT: usize = 64;
const DESC: usize = 72;
const COMMAND: usize = BANK + COUNT * DESC;
const DATA: usize = COMMAND + 256;
const END: usize = 62 * 1024; // WMI management follows, then the HTT RX ring.
const _: () = assert!(DATA + MAX_ETH_FRAME.next_multiple_of(4) <= END);
const PREFETCH: usize = 50; // ath10k/htt.c: 802.11, VLAN, LLC and IP priority, then round up to words.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error { Busy, Pool, Ring, Frame, Completion, Failed }

#[derive(Debug, PartialEq, Eq)]
enum Stage { Fresh, Bank, Idle, Frame, Failed }

pub struct Transmitter {
    stage: Stage,
    base: u64,
    slot: u32,
    id: u16,
    copied: bool,
    status: Option<bool>,
}

impl Default for Transmitter {
    fn default() -> Self { Self::new() }
}

impl Transmitter {
    /// One per firmware start, across joins and rekeys.
    pub const fn new() -> Self {
        Self { stage: Stage::Fresh, base: 0, slot: START, id: 0, copied: false, status: None }
    }

    /// A timeout or transport error leaves any outstanding DMA with the firmware until reset.
    pub fn fail(&mut self) { self.stage = Stage::Failed; }

    fn stop<T>(&mut self, error: Error) -> Result<T, Error> {
        self.fail();
        Err(error)
    }

    fn check_pool(&mut self, dma: &impl Pool) -> Result<(), Error> {
        if self.stage == Stage::Failed { return Err(Error::Failed); }
        if dma.base() != self.base || dma.len() != SURVEY_POOL_SIZE { return self.stop(Error::Pool); }
        Ok(())
    }

    fn check_ring(&mut self, io: &impl CeBus, dma: &impl Pool, write: u32) -> Result<u32, Error> {
        self.check_pool(dma)?;
        if io.read32(CE + REG_SR_BA_LO) != (self.base + RING as u64) as u32
            || io.read32(CE + REG_SR_BA_HI) != 0 || io.read32(CE + REG_SR_SIZE) != SLOTS
            || io.read32(CE + REG_SR_WR_INDEX) != write {
            return self.stop(Error::Ring);
        }
        Ok(io.read32(CE + REG_CURRENT_SRRI))
    }

    // HTC endpoint 2 is creditless. Coalesce the descriptor and its prefetch into a single CE4 payload.
    fn post(&mut self, io: &mut impl CeBus, dma: &mut impl Pool, payload: usize) {
        dma.store(COMMAND, 2 | ((payload as u32) << 16));
        // Bank setup follows EP2 version and ring setup. Data uses the direct, unsequenced HTT fast path.
        dma.store(COMMAND + 4, if self.stage == Stage::Bank { START << 8 } else { 0 });
        let desc = RING + 16 * self.slot as usize;
        dma.store(desc, (self.base + COMMAND as u64) as u32);
        dma.store(desc + 4, 0);
        dma.store(desc + 8, (8 + payload) as u32);
        dma.store(desc + 12, 0);
        self.copied = false;
        dma.barrier();
        io.write32(CE + REG_SR_WR_INDEX, (self.slot + 1) % SLOTS);
    }

    /// Register one compact bank in the existing grant. This command has no separate HTT acknowledgement.
    pub fn configure(&mut self, io: &mut impl CeBus, dma: &mut impl Pool) -> Result<(), Error> {
        if self.stage != Stage::Fresh { return Err(Error::Busy); }
        let base = dma.base();
        if base == 0 || base & 4095 != 0 || base > (1u64 << 32) - SURVEY_POOL_SIZE as u64
            || (base < 0x8890_0000 && base + SURVEY_POOL_SIZE as u64 > 0x8870_0000) {
            return self.stop(Error::Pool);
        }
        self.base = base;
        if self.check_ring(io, dma, START)? != START { return self.stop(Error::Ring); }
        for p in (BANK..END).step_by(4) { dma.store(p, 0); }
        let body = COMMAND + 8;
        dma.store(body, u32::from_le_bytes([6, 0, 1, DESC as u8]));
        dma.store(body + 4, (base + BANK as u64) as u32);
        dma.store(body + 36, ((COUNT - 1) as u32) << 16);
        dma.store(body + 60, 1); // one-byte depth entries, optional host queue state disabled.
        self.stage = Stage::Bank;
        self.post(io, dma, 64);
        Ok(())
    }

    /// The supplicant alone requests clear EAPOL before pairwise key installation.
    pub fn submit(&mut self, io: &mut impl CeBus, dma: &mut impl Pool, frame: &[u8], no_encrypt: bool) -> Result<(), Error> {
        if self.stage != Stage::Idle { return Err(Error::Busy); }
        if !(MIN_ETH_FRAME..=MAX_ETH_FRAME).contains(&frame.len()) || (no_encrypt && frame[12..14] != [0x88, 0x8e]) {
            return Err(Error::Frame);
        }
        if self.check_ring(io, dma, self.slot)? != self.slot { return self.stop(Error::Ring); }
        let ext = BANK + usize::from(self.id) * DESC;
        let len = frame.len() as u32;
        let prefetch = frame.len().min(PREFETCH).next_multiple_of(4);
        for (i, bytes) in frame.chunks(4).enumerate() {
            let mut b = [0; 4];
            b[..bytes.len()].copy_from_slice(bytes);
            let value = u32::from_le_bytes(b);
            dma.store(DATA + 4 * i, value);
            if i * 4 < prefetch { dma.store(COMMAND + 28 + 4 * i, value); }
        }
        // Continuous 64-bit descriptor: 24 bytes of disabled offloads, one fragment and five zero entries.
        dma.store(ext + 24, (self.base + DATA as u64) as u32);
        dma.store(ext + 28, len << 16);
        let flags0 = (2 << 5) | (u8::from(no_encrypt) << 2);
        // TX_FRM, Ethernet, vdev 0, TID 0, POSTPONED to request normal completion rather than inspection.
        dma.store(COMMAND + 8, u32::from_le_bytes([1, flags0, 0, 8]));
        dma.store(COMMAND + 12, len | (u32::from(self.id) << 16));
        dma.store(COMMAND + 16, (self.base + ext as u64) as u32);
        dma.store(COMMAND + 20, 0);
        dma.store(COMMAND + 24, 0xffff);
        self.stage = Stage::Frame;
        self.status = None;
        self.post(io, dma, 20 + prefetch);
        Ok(())
    }

    /// CE4 consumption may arrive before or after the firmware status on CE1.
    pub fn reap(&mut self, io: &impl CeBus, dma: &impl Pool) -> Result<bool, Error> {
        if !matches!(self.stage, Stage::Bank | Stage::Frame) { return Err(Error::Busy); }
        if self.copied { return Ok(true); }
        let next = (self.slot + 1) % SLOTS;
        let done = self.check_ring(io, dma, next)?;
        if done == self.slot { return Ok(false); }
        if done != next { return self.stop(Error::Ring); }
        dma.barrier();
        self.slot = next;
        self.copied = true;
        if self.stage == Stage::Bank { self.stage = Stage::Idle; }
        Ok(true)
    }

    /// Only a single ID is outstanding. Discard, no-ACK and postpone are unsuccessful completions.
    pub fn complete(&mut self, payload: &[u8]) -> Result<(), Error> {
        if self.stage != Stage::Frame || self.status.is_some() || payload.len() < 6
            || payload[0] != HTT_T2H_TX_COMPL_IND || payload[2] != 1
            || u16::from_le_bytes([payload[4], payload[5]]) != self.id || payload[1] & 7 > 3 {
            return self.stop(Error::Completion);
        }
        self.status = Some(payload[1] & 7 == 0);
        Ok(())
    }

    /// Some(true) is the only success. Retire both copies of the frame, including any EAPOL bytes.
    pub fn finish(&mut self, dma: &mut impl Pool) -> Result<Option<bool>, Error> {
        self.check_pool(dma)?;
        if self.stage != Stage::Frame { return Err(Error::Busy); }
        let Some(status) = self.status.filter(|_| self.copied) else { return Ok(None); };
        let ext = BANK + usize::from(self.id) * DESC;
        dma.store(ext + 24, 0);
        dma.store(ext + 28, 0);
        for p in (COMMAND..DATA + MAX_ETH_FRAME.next_multiple_of(4)).step_by(4) { dma.store(p, 0); }
        dma.barrier();
        self.id = (self.id + 1) % COUNT as u16;
        self.stage = Stage::Idle;
        Ok(Some(status))
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{cell::Cell, vec, vec::Vec};

    const BASE: u64 = 0xb700_0000;
    struct Memory { words: Vec<u32>, base: u64, barriers: Cell<usize> }
    impl Pool for Memory {
        fn base(&self) -> u64 { self.base }
        fn len(&self) -> usize { self.words.len() * 4 }
        fn load(&self, at: usize) -> u32 { self.words[at / 4] }
        fn store(&mut self, at: usize, value: u32) {
            assert_eq!(at % 4, 0);
            assert!((2048..2560).contains(&at) || (55296..63488).contains(&at));
            self.words[at / 4] = value;
        }
        fn barrier(&self) { self.barriers.set(self.barriers.get() + 1); }
    }
    struct Ce { base: u32, write: u32, read: u32 }
    impl CeBus for Ce {
        fn read32(&self, addr: usize) -> u32 {
            match addr - CE {
                REG_SR_BA_LO => self.base, REG_SR_BA_HI => 0, REG_SR_SIZE => 32,
                REG_SR_WR_INDEX => self.write, REG_CURRENT_SRRI => self.read,
                _ => panic!("unexpected read"),
            }
        }
        fn write32(&mut self, addr: usize, value: u32) {
            assert_eq!(addr, CE + REG_SR_WR_INDEX);
            assert_eq!(value, (self.write + 1) % 32);
            self.write = value;
        }
    }

    fn fresh() -> (Transmitter, Ce, Memory) {
        (Transmitter::new(), Ce { base: BASE as u32 + 2048, write: 2, read: 2 },
            Memory { words: vec![0xcccccccc; SURVEY_POOL_SIZE / 4], base: BASE, barriers: Cell::new(0) })
    }

    fn ready() -> (Transmitter, Ce, Memory) {
        let (mut tx, mut ce, mut dma) = fresh();
        tx.configure(&mut ce, &mut dma).unwrap();
        assert!(!tx.reap(&ce, &dma).unwrap());
        assert_eq!(tx.submit(&mut ce, &mut dma, &[0; 14], false), Err(Error::Busy));
        ce.read = ce.write;
        assert!(tx.reap(&ce, &dma).unwrap());
        (tx, ce, dma)
    }

    #[test]
    fn bank_uses_the_tail_of_the_existing_pool_and_no_management_or_rx_bytes() {
        let (tx, ce, dma) = ready();
        assert_eq!((tx.id, ce.write, dma.barriers.get()), (0, 3, 2));
        assert_eq!(dma.load(2048 + 32), 0xb700_ea00);
        assert_eq!(dma.load(2048 + 40), 72);
        assert_eq!(dma.load(COMMAND), 0x0040_0002);
        assert_eq!(dma.load(COMMAND + 4), 0x0000_0200);
        assert_eq!(dma.load(COMMAND + 8), 0x4801_0006);
        assert_eq!(dma.load(COMMAND + 12), 0xb700_d800);
        assert_eq!(dma.load(COMMAND + 44), 63 << 16);
        assert_eq!(dma.load(COMMAND + 68), 1);
        assert!((BANK..COMMAND).step_by(4).all(|p| dma.load(p) == 0));
        assert_eq!(dma.load(END), 0xcccccccc);
    }

    #[test]
    fn eapol_prefetch_length_and_retirement_need_both_confirmations() {
        let (mut tx, mut ce, mut dma) = ready();
        let mut eth = [0xab; 15];
        assert_eq!(tx.submit(&mut ce, &mut dma, &eth, true), Err(Error::Frame));
        eth[12..14].copy_from_slice(&[0x88, 0x8e]);
        tx.submit(&mut ce, &mut dma, &eth, true).unwrap();
        assert_eq!(dma.load(2048 + 48 + 8), 44);
        assert_eq!(dma.load(COMMAND), 0x0024_0002);
        assert_eq!(dma.load(COMMAND + 4), 0);
        assert_eq!(dma.load(COMMAND + 8), 0x0800_4401);
        assert_eq!(dma.load(COMMAND + 12), 15);
        assert_eq!(dma.load(COMMAND + 16), 0xb700_d800);
        assert_eq!(dma.load(COMMAND + 24), 0xffff);
        assert_eq!(dma.load(COMMAND + 40), 0x00ab_8e88);
        assert_eq!(dma.load(BANK + 24), 0xb700_eb00);
        assert_eq!(dma.load(BANK + 28), 15 << 16);
        assert_eq!(dma.load(DATA + 12), 0x00ab_8e88);
        tx.complete(&[7, 0x88, 1, 0, 0, 0, 0xff, 0xff]).unwrap();
        assert_eq!(tx.finish(&mut dma), Ok(None));
        assert_eq!(tx.submit(&mut ce, &mut dma, &eth, true), Err(Error::Busy));
        ce.read = ce.write;
        assert_eq!(tx.reap(&ce, &dma), Ok(true));
        assert_eq!(tx.finish(&mut dma), Ok(Some(true)));
        assert!((BANK..END).step_by(4).all(|p| dma.load(p) == 0));
        tx.submit(&mut ce, &mut dma, &eth, false).unwrap();
        assert_eq!(dma.load(COMMAND + 8), 0x0800_4001);
    }

    #[test]
    fn copy_alone_is_not_an_ack_and_only_retired_ids_can_wrap() {
        let (mut tx, mut ce, mut dma) = ready();
        for i in 0..130 {
            let id = i % 64;
            tx.submit(&mut ce, &mut dma, &[0x55; 1514], false).unwrap();
            assert_eq!(dma.load(COMMAND + 8), 0x0800_4001);
            assert_eq!(dma.load(COMMAND + 12), 1514 | (u32::from(id) << 16));
            assert_eq!(dma.load(COMMAND), 0x0048_0002);
            assert_eq!(dma.load(COMMAND + 16), 0xb700_d800 + u32::from(id) * 72);
            assert_eq!(dma.load(DATA + 1512), 0x5555);
            ce.read = ce.write;
            assert_eq!(tx.reap(&ce, &dma), Ok(true));
            assert_eq!(tx.finish(&mut dma), Ok(None));
            tx.complete(&[7, i % 4, 1, 0, id, 0]).unwrap();
            assert_eq!(tx.finish(&mut dma), Ok(Some(i % 4 == 0)));
        }
    }

    #[test]
    fn untrusted_completion_or_timeout_cannot_recycle_the_grant() {
        for payload in [&[7, 0, 1, 0, 0][..], &[7, 0, 0, 0, 0, 0], &[7, 0, 2, 0, 0, 0, 1, 0],
                        &[7, 0, 1, 0, 1, 0], &[7, 4, 1, 0, 0, 0], &[8, 0, 1, 0, 0, 0], &[]] {
            let (mut tx, mut ce, mut dma) = ready();
            tx.submit(&mut ce, &mut dma, &[0xaa; 14], false).unwrap();
            if payload.is_empty() { tx.fail(); }
            else { assert_eq!(tx.complete(payload), Err(Error::Completion)); }
            assert_eq!(tx.finish(&mut dma), Err(Error::Failed));
            assert!(tx.submit(&mut ce, &mut dma, &[0; 14], false).is_err());
            assert_eq!(dma.load(DATA), 0xaaaaaaaa);
        }
    }

    #[test]
    fn duplicate_firmware_completion_and_replaced_pool_cannot_release_a_frame() {
        let (mut tx, mut ce, mut dma) = ready();
        tx.submit(&mut ce, &mut dma, &[0x55; 64], false).unwrap();
        tx.complete(&[7, 0, 1, 0, 0, 0]).unwrap();
        assert_eq!(tx.complete(&[7, 0, 1, 0, 0, 0]), Err(Error::Completion));
        assert_eq!(tx.finish(&mut dma), Err(Error::Failed));
        let (mut tx, mut ce, mut dma) = ready();
        tx.submit(&mut ce, &mut dma, &[0x55; 64], false).unwrap();
        ce.read = ce.write;
        tx.reap(&ce, &dma).unwrap();
        tx.complete(&[7, 0, 1, 0, 0, 0]).unwrap();
        dma.base += 4096;
        assert_eq!(tx.finish(&mut dma), Err(Error::Pool));
        assert_eq!(dma.load(DATA), 0x55555555);
    }

    #[test]
    fn reject_invalid_grants_ring_divergence_and_wrong_size_before_any_write() {
        for p in [0, 1, 0x8870_0000, 0x886f_f000, u32::MAX as u64 + 1, 0xffff_f000] {
            let (mut tx, mut ce, mut dma) = fresh();
            dma.base = p;
            assert_eq!(tx.configure(&mut ce, &mut dma), Err(Error::Pool));
            assert_eq!(ce.write, 2);
        }
        let (mut tx, mut ce, mut dma) = fresh();
        dma.words.pop();
        assert_eq!(tx.configure(&mut ce, &mut dma), Err(Error::Pool));
        let (mut tx, mut ce, mut dma) = ready();
        for n in [0, 13, 1515] {
            assert_eq!(tx.submit(&mut ce, &mut dma, &vec![0; n], false), Err(Error::Frame));
        }
        ce.base += 16;
        assert_eq!(tx.submit(&mut ce, &mut dma, &[0; 14], false), Err(Error::Ring));
        assert_eq!(ce.write, 3);
        let (mut tx, mut ce, mut dma) = ready();
        tx.submit(&mut ce, &mut dma, &[0; 14], false).unwrap();
        ce.read = 5;
        assert_eq!(tx.reap(&ce, &dma), Err(Error::Ring));
    }
}
