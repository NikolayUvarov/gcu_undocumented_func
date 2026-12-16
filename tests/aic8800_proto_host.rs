//! aic8800's protocol layers (205-DRV-0141) against a model of the AIC8800D80's function 1 written here from the same
//! reading of Linux's aic8800 drivers as the code: its v3 registers, its FIFOs, a boot ROM that answers the debug task's
//! messages from a memory map, a firmware that answers the MAC's. The bus (padding, credits, the receive status and its
//! records), the messages (framing, CRC-8, confirms and what is not one), the firmware load (the chip's words, the
//! patch table, every image in 1024-byte block writes, the patch area, the start, a binding) and the radio's start, and
//! the scan's request and results. The images and the table are made-up bytes, the networks made-up frames: nothing here
//! is the chip's own behaviour or a firmware file (MC-12.1). One test runs the same model behind the Allwinner
//! controller's model (tests/sdio_model.rs) through sunxi_mmc's sdio.rs.
#![allow(dead_code)]
#[path = "../sunxi_mmc/src/host.rs"] mod host;
#[path = "../sunxi_mmc/src/sdio.rs"] mod sdio;
#[path = "sdio_model.rs"] mod model;
#[path = "../aic8800/src/bus.rs"] mod bus;
#[path = "../aic8800/src/msg.rs"] mod msg;
#[path = "../aic8800/src/fw.rs"] mod fw;
#[path = "../aic8800/src/scan.rs"] mod scan;

use bus::{Bad, Error, Pending, Record, Sdio};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

const PATTERN: u32 = 0xADDE_DE2A;

// A firmware message record as the chip sends it: header (length after it, type 0x11, CRC-8), id, two task ids, the
// parameter length, the pattern, the parameters, zeros to a word.
fn e2a(id: u16, param: &[u8]) -> Vec<u8> {
    let length = msg::E2A_HEADER + param.len();
    let mut out = bus::record_header(length, bus::TYPE_MESSAGE).to_vec();
    out.extend_from_slice(&id.to_le_bytes());
    out.extend_from_slice(&msg::DRV_TASK.to_le_bytes());
    out.extend_from_slice(&msg::task(id).to_le_bytes());
    out.extend_from_slice(&(param.len() as u16).to_le_bytes());
    out.extend_from_slice(&PATTERN.to_le_bytes());
    out.extend_from_slice(param);
    while out.len() % 4 != 0 { out.push(0); }
    out
}

// A configuration record of another kind (print text, data confirm).
fn cfg_record(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut out = bus::record_header(body.len(), kind).to_vec();
    out.extend_from_slice(body);
    while out.len() % 4 != 0 { out.push(0); }
    out
}

// A data record: its length leaves out the 60-byte RX header the record starts with.
fn data_record(payload: usize) -> Vec<u8> {
    let mut out = vec![0u8; bus::RX_HW_HEADER + payload];
    out[..2].copy_from_slice(&(payload as u16).to_le_bytes());
    out[2] = 0;
    for (k, b) in out[bus::RX_HW_HEADER..].iter_mut().enumerate() { *b = k as u8; }
    while out.len() % 4 != 0 { out.push(0); }
    out
}

// Linux's formulation of the D80 header CRC, bit by bit with the data bit folded after the shift, as a reference.
fn crc8_reference(bytes: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &byte in bytes {
        for bit in (0..8).rev() {
            let msb = crc & 0x80 != 0;
            crc <<= 1;
            if msb { crc ^= 0x07; }
            if byte >> bit & 1 != 0 { crc ^= 0x07; }
        }
    }
    crc
}

/// The chip's side: function 1's registers and FIFOs, and the messages' answers.
struct Fw {
    regs: [u8; 0x20],
    writes: Vec<(u8, u32, u8)>,
    awake_after: u32,
    wakes: u32,
    pending: u8,
    credits: VecDeque<u8>,
    credit: u8,
    credit_reads: u32,
    statuses: VecDeque<u8>,
    bytemode_len: u8,
    reads: VecDeque<Vec<u8>>,
    read_lengths: Vec<usize>,
    frames: Vec<Vec<u8>>,
    requests: Vec<(u16, Vec<u8>)>,
    mem: HashMap<u32, u8>,
    words: Vec<(u32, u32)>,
    preset: HashMap<u32, u32>,
    started: Option<(u32, u32)>,
    silent: HashSet<u16>,
    answers: HashMap<u16, Vec<u8>>,
    before: HashMap<u16, Vec<Vec<u8>>>,
    after: HashMap<u16, Vec<Vec<u8>>>,
    binding_ind: Option<[u8; 16]>,
    binding_status: u8,
    data: Vec<Vec<u8>>,
}

impl Fw {
    fn new() -> Self {
        let mut preset = HashMap::new();
        // Revision 0x07 (U03) in bits 21:16, not an "H" chip; subrevision 0x82 in bits 11:4.
        preset.insert(fw::CHIP_ID_ADDR, 0x0007_0000 | 0x1234);
        preset.insert(fw::SUBREV_ADDR, 0x82 << 4);
        preset.insert(fw::PATCH_CONFIG_PTR, 0x0018_0000);
        preset.insert(fw::PATCH_STRUCT_PTR, 0x0018_8000);
        preset.insert(fw::VERSION_ADDR, 0x0609_0200);
        preset.insert(fw::PATCH_BUFFER_PTR, 0x0018_9000);
        Fw {
            regs: [0; 0x20], writes: Vec::new(), awake_after: 1, wakes: 0, pending: 0, credits: VecDeque::new(), credit: 8,
            credit_reads: 0, statuses: VecDeque::new(), bytemode_len: 0, reads: VecDeque::new(), read_lengths: Vec::new(),
            frames: Vec::new(), requests: Vec::new(), mem: HashMap::new(), words: Vec::new(), preset, started: None,
            silent: HashSet::new(), answers: HashMap::new(), before: HashMap::new(), after: HashMap::new(), binding_ind: None,
            binding_status: 0, data: Vec::new(),
        }
    }
    fn word(&self, address: u32) -> u32 {
        if let Some(&w) = self.preset.get(&address) { return w; }
        u32::from_le_bytes(core::array::from_fn(|k| *self.mem.get(&(address + k as u32)).unwrap_or(&0)))
    }
    fn reg_read(&mut self, address: u32) -> u8 {
        match address {
            bus::INTR_PENDING => if self.wakes >= self.awake_after { self.pending | bus::AWAKE } else { self.pending & !bus::AWAKE },
            bus::FLOW_CTRL_Q1 => { self.credit_reads += 1; self.credits.pop_front().unwrap_or(self.credit) }
            bus::MISC_INT_STATUS => {
                if let Some(status) = self.statuses.pop_front() { return status; }
                match self.reads.front() { Some(r) => r.len().div_ceil(bus::BLOCK) as u8, None => 0 }
            }
            bus::BYTEMODE_LEN => self.bytemode_len,
            a => self.regs[a as usize],
        }
    }
    fn reg_write(&mut self, address: u32, value: u8) {
        self.writes.push((1, address, value));
        match address {
            bus::INTR_TO_DEVICE => { if value == bus::WAKE { self.wakes += 1; } self.regs[2] = value; }
            bus::INTR_PENDING => self.pending = value & !bus::AWAKE,
            a => self.regs[a as usize] = value,
        }
    }
    fn fifo_read(&mut self, out: &mut [u8]) {
        self.read_lengths.push(out.len());
        out.fill(0);
        if let Some(r) = self.reads.pop_front() {
            let n = r.len().min(out.len());
            out[..n].copy_from_slice(&r[..n]);
        }
    }
    fn queue(&mut self, records: Vec<Vec<u8>>) { self.reads.push_back(records.concat()); }

    // A frame from the host, checked as the chip would take it, then answered.
    fn fifo_write(&mut self, data: &[u8]) {
        assert_eq!(data.len() % bus::BLOCK, 0, "frames go in whole blocks");
        let header = &data[..4];
        assert_eq!(header[3], crc8_reference(&header[..3]), "the D80's header CRC");
        let length = u16::from_le_bytes([header[0], header[1] & 0x0F]) as usize + 4;
        assert!(length <= data.len());
        if length % bus::BLOCK != 0 { assert!(length.next_multiple_of(4) + bus::TAIL <= data.len(), "a tail word follows"); }
        assert!(data[length..].iter().all(|&b| b == 0), "zeros after the frame");
        self.frames.push(data.to_vec());
        if header[2] == bus::TYPE_DATA { self.data.push(data[..length].to_vec()); return; }
        assert_eq!(header[2], bus::TYPE_MESSAGE);
        assert_eq!(&data[4..8], &[0, 0, 0, 0], "the zero word");
        let id = msg::u16_at(data, 8);
        assert_eq!(msg::u16_at(data, 10), msg::task(id), "destination is the id's task");
        assert_eq!(msg::u16_at(data, 12), msg::DRV_TASK);
        let param_len = msg::u16_at(data, 14) as usize;
        assert_eq!(msg::A2E_HEADER + param_len, length, "the header's length counts the message");
        let param = data[16..16 + param_len].to_vec();
        self.requests.push((id, param.clone()));
        if self.silent.contains(&id) { return; }
        let answer = self.answer(id, &param);
        let Some(confirm) = msg::confirm_of(id) else { return };
        let mut records = self.before.remove(&id).unwrap_or_default();
        records.push(e2a(confirm, &self.answers.get(&id).cloned().unwrap_or(answer)));
        records.extend(self.after.remove(&id).unwrap_or_default());
        self.queue(records);
    }

    // The confirm's parameters a request gets.
    fn answer(&mut self, id: u16, p: &[u8]) -> Vec<u8> {
        let u32_at = |at: usize| msg::u32_at(p, at);
        match id {
            msg::DBG_MEM_WRITE_REQ => {
                let (address, value) = (u32_at(0), u32_at(4));
                self.words.push((address, value));
                for (k, b) in value.to_le_bytes().iter().enumerate() { self.mem.insert(address + k as u32, *b); }
                p[..8].to_vec()
            }
            msg::DBG_MEM_READ_REQ => {
                let address = u32_at(0);
                [address.to_le_bytes(), self.word(address).to_le_bytes()].concat()
            }
            msg::DBG_MEM_BLOCK_WRITE_REQ => {
                assert_eq!(p.len(), msg::BLOCK_WRITE_PARAM, "the whole structure always");
                let (address, size) = (u32_at(0), u32_at(4) as usize);
                assert!(size > 0 && size <= 1024);
                assert!(p[8 + size..].iter().all(|&b| b == 0));
                for k in 0..size { self.mem.insert(address + k as u32, p[8 + k]); }
                vec![0; 4]
            }
            msg::DBG_START_APP_REQ => {
                self.started = Some((u32_at(0), u32_at(4)));
                if let Some(data) = self.binding_ind { self.before.entry(id).or_default().push(e2a(msg::DBG_BINDING_IND, &data)); }
                0x0000_0042u32.to_le_bytes().to_vec()
            }
            msg::DBG_BINDING_REQ => vec![self.binding_status, 0, 0, 0],
            msg::MM_SET_STACK_START_REQ => vec![1, 0x20],
            msg::MM_GET_FW_VERSION_REQ => { let mut v = vec![0u8; 64]; let text = b"made-up 1.0"; v[0] = text.len() as u8; v[1..1 + text.len()].copy_from_slice(text); v }
            msg::MM_SET_RF_CALIB_REQ => [0x10u32, 0x20, 0x30, 0x40].iter().flat_map(|w| w.to_le_bytes()).collect(),
            msg::MM_GET_MAC_ADDR_REQ => vec![0x02, 0xA1, 0xC8, 0x00, 0x00, 0x01],
            msg::MM_VERSION_REQ => { let mut v = vec![0u8; 28]; v[..4].copy_from_slice(&0x0006_0901u32.to_le_bytes()); v[24] = 32; v[26] = 4; v }
            msg::MM_ADD_IF_REQ => vec![0, 0],
            msg::SCANU_START_REQ => vec![p[366], 0, 0],
            _ => vec![0; 4],
        }
    }
}

/// The model as `Sdio` directly: CMD52 and CMD53 to function 1, function 0's writes noted, a clock of 1 µs a reading.
struct Direct { fw: Rc<RefCell<Fw>>, now: u64, f0: Vec<(u32, u8)>, ops: Vec<&'static str>, fail_at: Option<u32> }

impl Direct {
    fn new() -> Self { Direct { fw: Rc::new(RefCell::new(Fw::new())), now: 0, f0: Vec::new(), ops: Vec::new(), fail_at: None } }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Crc;

impl Sdio for Direct {
    type Fault = Crc;
    fn read_byte(&mut self, function: u8, address: u32) -> Result<u8, Crc> {
        assert_eq!(function, 1);
        if self.fail_at == Some(address) { return Err(Crc); }
        Ok(self.fw.borrow_mut().reg_read(address))
    }
    fn write_byte(&mut self, function: u8, address: u32, value: u8) -> Result<(), Crc> {
        if function == 0 { self.f0.push((address, value)); self.ops.push("f0"); return Ok(()); }
        self.ops.push("f1");
        self.fw.borrow_mut().reg_write(address, value);
        Ok(())
    }
    fn read_fifo(&mut self, function: u8, address: u32, out: &mut [u8]) -> Result<(), Crc> {
        assert_eq!((function, address), (1, bus::RD_FIFO));
        assert_eq!(out.len() % 4, 0);
        self.fw.borrow_mut().fifo_read(out);
        Ok(())
    }
    fn write_fifo(&mut self, function: u8, address: u32, data: &[u8]) -> Result<(), Crc> {
        assert_eq!((function, address), (1, bus::WR_FIFO));
        self.fw.borrow_mut().fifo_write(data);
        Ok(())
    }
    fn set_block_size(&mut self, function: u8, size: u16) -> Result<(), Crc> { assert_eq!((function, size), (1, 512)); self.ops.push("block"); Ok(()) }
    fn enable(&mut self, function: u8) -> Result<(), Crc> { assert_eq!(function, 1); self.ops.push("enable"); Ok(()) }
    fn now_ns(&mut self) -> u64 { self.now += 1_000; self.now }
    fn pause(&mut self, ns: u64) { self.now += ns; }
}

fn control() -> (msg::Control<Direct>, Rc<RefCell<Fw>>) {
    let d = Direct::new();
    let fw = d.fw.clone();
    (msg::Control::new(d), fw)
}

// ---- the bus ----

#[test]
fn header_crc_is_crc8_smbus_and_linux_s_bitwise_form() {
    assert_eq!(bus::crc8(b"123456789"), 0xF4);
    let mut x = 0x1234_5678u32;
    for _ in 0..2000 {
        x ^= x << 13; x ^= x >> 17; x ^= x << 5;
        let header = x.to_le_bytes();
        assert_eq!(bus::crc8(&header[..3]), crc8_reference(&header[..3]));
    }
    let h = bus::record_header(0x0ABC, 0x11);
    assert_eq!(h[..3], [0xBC, 0x0A, 0x11]);
    assert_eq!(bus::record_header(0x1FFF, 0x11)[1], 0x0F, "12 bits of length");
}

#[test]
fn frames_go_in_whole_blocks_with_a_tail_word() {
    for (length, message, data) in [
        (1, 512, 512), (16, 512, 512), (504, 512, 512), (507, 1024, 512), (508, 1024, 512), (512, 512, 512),
        (513, 1024, 1024), (1020, 1536, 1024), (1048, 1536, 1536), (1536, 1536, 1536),
    ] {
        assert_eq!(bus::message_length(length), message, "message of {length}");
        assert_eq!(bus::data_length(length), data, "data of {length}");
    }
}

#[test]
fn receive_status_decodes_both_queues_blocks_and_byte_mode() {
    assert_eq!(bus::decode(0), Pending::None);
    assert_eq!(bus::decode(1), Pending::Blocks { count: 1, second: false });
    assert_eq!(bus::decode(0x70), Pending::Blocks { count: 0x70, second: false });
    assert_eq!(bus::decode(120), Pending::Bytes { second: false });
    assert_eq!(bus::decode(0x71), Pending::Blocks { count: 1, second: true });
    assert_eq!(bus::decode(0x77), Pending::Bytes { second: true });
    assert_eq!(bus::decode(0x7F), Pending::Bytes { second: true });
    assert_eq!(bus::decode(0x7A), Pending::Blocks { count: 2, second: true });
    assert_eq!(bus::decode(0x80), Pending::Blocks { count: 0, second: true });
    assert_eq!(bus::decode(0x83), Pending::Blocks { count: 3, second: true });
    for status in 1..=0x70u8 { assert_eq!(bus::decode(status), Pending::Blocks { count: status, second: false }); }
}

#[test]
fn init_sets_blocks_function_vendor_byte_mode_and_interrupts_in_order() {
    let mut d = Direct::new();
    bus::init(&mut d).unwrap();
    assert_eq!(d.ops, ["block", "enable", "f0", "f1", "f0", "f1"]);
    assert_eq!(d.f0, [(bus::F0_VENDOR_F2, 0x7F), (bus::CCCR_INT_ENABLE, 0x07)]);
    assert_eq!(d.fw.borrow().writes, [(1, bus::BYTEMODE_ENABLE, 1), (1, bus::INTR_ENABLE, 0x07)]);
}

#[test]
fn wake_writes_until_awake_and_gives_up_after_twenty() {
    let mut d = Direct::new();
    d.fw.borrow_mut().awake_after = 3;
    bus::wake(&mut d).unwrap();
    assert_eq!(d.fw.borrow().wakes, 3);
    let mut d = Direct::new();
    d.fw.borrow_mut().awake_after = u32::MAX;
    d.fw.borrow_mut().pending = 0x01;
    assert_eq!(bus::wake(&mut d), Err(Error::Asleep(0x01)));
    assert_eq!(d.fw.borrow().wakes, bus::WAKE_WRITES);
    let mut d = Direct::new();
    d.fail_at = Some(bus::INTR_PENDING);
    assert_eq!(bus::wake(&mut d), Err(Error::Bus(Crc)));
}

#[test]
fn a_message_waits_for_credits_that_cover_it_and_never_overruns_them() {
    let mut d = Direct::new();
    d.fw.borrow_mut().credits = VecDeque::from([0, 0, 0, 1]);
    let mut buffer = [0xEEu8; 1536];
    let n = msg::request(&mut buffer, msg::MM_RESET_REQ, &[]).unwrap();
    assert_eq!(bus::send_message(&mut d, &mut buffer, n), Ok(512));
    assert_eq!(d.fw.borrow().credit_reads, 4);
    // 1536 bytes need two buffers: one is not enough (Linux's `len < credits * 1536`).
    let mut d = Direct::new();
    d.fw.borrow_mut().credit = 1;
    let param = msg::mem_block_write(0x1000, &[7; 1024]).unwrap();
    let n = msg::request(&mut buffer, msg::DBG_MEM_BLOCK_WRITE_REQ, &param).unwrap();
    assert_eq!(bus::send_message(&mut d, &mut buffer, n), Err(Error::NoCredit(1, 1536)));
    assert!(d.fw.borrow().frames.is_empty());
    assert!(d.now >= bus::CREDIT_NS);
    d.fw.borrow_mut().credit = 2;
    assert_eq!(bus::send_message(&mut d, &mut buffer, n), Ok(1536));
    // A frame that does not fit its buffer once padded is refused before the bus.
    assert_eq!(bus::send_message(&mut d, &mut buffer[..1040], 1040), Err(Error::Length(1040)));
    assert_eq!(bus::send_message(&mut d, &mut buffer, 0), Err(Error::Length(0)));
}

#[test]
fn data_keeps_two_credits_for_messages() {
    let mut d = Direct::new();
    d.fw.borrow_mut().credits = VecDeque::from([2, 2, 3]);
    let mut buffer = [0u8; 1024];
    buffer[..4].copy_from_slice(&bus::record_header(100, bus::TYPE_DATA));
    assert_eq!(bus::send_data(&mut d, &mut buffer, 104), Ok(512));
    assert_eq!(d.fw.borrow().credit_reads, 3);
    assert_eq!(d.fw.borrow().data.len(), 1);
}

#[test]
fn receive_reads_what_the_status_names_and_acknowledges_the_other_interrupt() {
    let mut d = Direct::new();
    let mut out = [0u8; 4096];
    assert_eq!(bus::receive(&mut d, &mut out), Ok(0));
    d.fw.borrow_mut().queue(vec![e2a(msg::MM_RESET_CFM, &[]); 50]);
    assert_eq!(bus::receive(&mut d, &mut out), Ok(1024), "800 bytes: two blocks");
    // OTHER: INTR_PENDING's soft interrupt cleared, its other bits kept; the status's low bits still name blocks.
    d.fw.borrow_mut().pending = 0x05;
    d.fw.borrow_mut().statuses = VecDeque::from([0x81]);
    d.fw.borrow_mut().queue(vec![e2a(msg::MM_RESET_CFM, &[])]);
    assert_eq!(bus::receive(&mut d, &mut out), Ok(512));
    assert_eq!(d.fw.borrow().pending, 0x04);
    // Byte mode: BYTEMODE_LEN words.
    d.fw.borrow_mut().statuses = VecDeque::from([120]);
    d.fw.borrow_mut().bytemode_len = 5;
    d.fw.borrow_mut().queue(vec![e2a(msg::MM_RESET_CFM, &[])]);
    assert_eq!(bus::receive(&mut d, &mut out), Ok(20));
    assert_eq!(&out[..16], &e2a(msg::MM_RESET_CFM, &[])[..]);
    assert_eq!(*d.fw.borrow().read_lengths.last().unwrap(), 20);
    d.fw.borrow_mut().statuses = VecDeque::from([120]);
    d.fw.borrow_mut().bytemode_len = 0;
    assert_eq!(bus::receive(&mut d, &mut out), Ok(0), "byte mode of nothing reads nothing");
}

#[test]
fn a_status_past_the_buffer_is_drained_then_refused() {
    let mut d = Direct::new();
    let mut out = [0u8; 1024];
    d.fw.borrow_mut().statuses = VecDeque::from([5]);
    assert_eq!(bus::receive(&mut d, &mut out), Err(Error::TooLong(2560)));
    assert_eq!(d.fw.borrow().read_lengths, [1024, 1024, 512], "drained in pieces the buffer holds");
    let mut small = [0u8; 100];
    d.fw.borrow_mut().statuses = VecDeque::from([1]);
    assert_eq!(bus::receive(&mut d, &mut small), Err(Error::Length(100)));
    d.fail_at = Some(bus::MISC_INT_STATUS);
    assert_eq!(bus::receive(&mut d, &mut out), Err(Error::Bus(Crc)));
}

#[test]
fn records_split_a_read_and_refuse_one_that_runs_past_it() {
    let read = [
        e2a(msg::SCANU_RESULT_IND, &[1, 2, 3]), cfg_record(bus::TYPE_PRINT, b"hello\n"), data_record(37),
        cfg_record(bus::TYPE_DATA_CFM, &[9; 8]), cfg_record(0x15, &[1]),
    ].concat();
    let mut padded = read.clone();
    padded.resize(1024, 0);
    let got: Vec<_> = bus::records(&padded).collect();
    assert_eq!(got.len(), 5);
    let Ok(Record::Message(m)) = got[0] else { panic!() };
    assert_eq!(msg::message(m).unwrap().param, &[1, 2, 3]);
    assert_eq!(msg::message(m).unwrap().pattern, PATTERN);
    assert_eq!(got[1], Ok(Record::Print(b"hello\n")));
    let Ok(Record::Data(d)) = got[2] else { panic!() };
    assert_eq!(d.len(), 60 + 37);
    assert_eq!(d[60..63], [0, 1, 2]);
    assert_eq!(got[3], Ok(Record::DataConfirm(&[9; 8])));
    assert_eq!(got[4], Ok(Record::Other(0x15, &[1])));
    // A record that claims more than the read: refused, the walk ends.
    let mut cut = e2a(msg::MM_RESET_CFM, &[0; 40]);
    cut.truncate(30);
    let got: Vec<_> = bus::records(&cut).collect();
    assert_eq!(got, [Err(Bad::Overrun(0, 52))]);
    let mut data = vec![0u8; 64];
    data[..2].copy_from_slice(&100u16.to_le_bytes());
    assert_eq!(bus::records(&data).collect::<Vec<_>>(), [Err(Bad::Overrun(0, 160))]);
    assert_eq!(bus::records(&[0u8; 512]).count(), 0, "a zero length ends the read");
    assert_eq!(bus::records(&[1, 0, 0x11]).count(), 0, "less than a header");
}

// ---- messages ----

#[test]
fn ids_follow_the_headers_order() {
    assert_eq!((msg::MM_RESET_REQ, msg::MM_ADD_IF_CFM, msg::MM_KEY_ADD_REQ), (0x0000, 0x0007, 0x0024));
    assert_eq!((msg::MM_SET_COEX_REQ, msg::MM_SET_RF_CONFIG_REQ, msg::MM_SET_RF_CALIB_REQ), (101, 103, 105), "103 as aicbsp's header says");
    assert_eq!((msg::MM_GET_MAC_ADDR_REQ, msg::MM_SET_STACK_START_REQ, msg::MM_GET_FW_VERSION_REQ), (0x73, 0x7B, 0x80));
    assert_eq!((msg::DBG_MEM_READ_REQ, msg::DBG_MEM_BLOCK_WRITE_REQ, msg::DBG_START_APP_REQ, msg::DBG_BINDING_IND), (0x400, 0x40B, 0x40D, 0x417));
    assert_eq!((msg::SCANU_START_REQ, msg::SCANU_RESULT_IND, msg::SCANU_START_CFM_ADDTIONAL), (0x1000, 0x1004, 0x1009));
    assert_eq!((msg::ME_CONFIG_REQ, msg::ME_CHAN_CONFIG_REQ, msg::ME_SET_CONTROL_PORT_REQ), (0x1400, 0x1402, 0x1404));
    assert_eq!((msg::SM_CONNECT_REQ, msg::SM_CONNECT_IND, msg::SM_DISCONNECT_IND), (0x1800, 0x1802, 0x1805));
    assert_eq!(msg::confirm_of(msg::SCANU_START_REQ), Some(msg::SCANU_START_CFM_ADDTIONAL));
    assert_eq!(msg::confirm_of(msg::DBG_MEM_BLOCK_WRITE_REQ), Some(msg::DBG_MEM_BLOCK_WRITE_CFM));
    assert_eq!(msg::confirm_of(msg::SCANU_RESULT_IND), None);
    assert_eq!(msg::name(msg::SM_CONNECT_IND), "SM_CONNECT_IND");
}

#[test]
fn a_request_is_header_zero_word_message_header_and_parameters() {
    let mut out = [0xAAu8; 64];
    let n = msg::request(&mut out, msg::DBG_MEM_WRITE_REQ, &msg::mem_write(0x4050_0058, 0x40)).unwrap();
    assert_eq!(n, 24);
    assert_eq!(out[..4], bus::record_header(20, 0x11));
    assert_eq!(out[4..24], [0, 0, 0, 0, 0x02, 0x04, 0x01, 0, 100, 0, 8, 0, 0x58, 0, 0x50, 0x40, 0x40, 0, 0, 0]);
    // The largest message that still fits the command buffer once padded, and one past it.
    let mut big = [0u8; 2048];
    assert!(msg::request(&mut big, msg::DBG_MEM_BLOCK_WRITE_REQ, &[0; 1512]).is_ok());
    assert!(msg::request(&mut big, msg::DBG_MEM_BLOCK_WRITE_REQ, &[0; 1516]).is_err(), "1532 bytes would pad to 2048");
    assert!(msg::request(&mut big[..20], msg::DBG_MEM_WRITE_REQ, &[0; 8]).is_err());
    assert!(msg::mem_block_write(0, &[]).is_err());
    assert!(msg::mem_block_write(0, &[0; 1025]).is_err());
    let p = msg::mem_block_write(0x0012_0400, &[5; 3]).unwrap();
    assert_eq!(p[..12], [0x00, 0x04, 0x12, 0, 3, 0, 0, 0, 5, 5, 5, 0]);
}

#[test]
fn a_firmware_message_is_bounded_by_its_record() {
    let r = e2a(msg::DBG_MEM_READ_CFM, &[1, 2, 3, 4, 5, 6, 7, 8]);
    let m = msg::message(&r[4..]).unwrap();
    assert_eq!((m.id, m.dest, m.src, m.param), (msg::DBG_MEM_READ_CFM, 100, msg::TASK_DBG, &[1u8, 2, 3, 4, 5, 6, 7, 8][..]));
    assert_eq!(msg::message(&r[4..15]), Err(Bad::Short(11, 12)));
    let mut long = r[4..].to_vec();
    long[6..8].copy_from_slice(&9u16.to_le_bytes());
    assert_eq!(msg::message(&long), Err(Bad::Short(20, 21)));
    let mut huge = vec![0u8; 12 + 1100];
    huge[6..8].copy_from_slice(&1100u16.to_le_bytes());
    assert!(msg::message(&huge).is_err(), "past the firmware's 1024 parameter bytes");
}

#[test]
fn confirms_refuse_short_parameters() {
    assert_eq!(msg::mem_read_cfm(&[0; 7]), Err(Bad::Param(7, 8)));
    assert_eq!(msg::version_cfm(&[0; 26]), Err(Bad::Param(26, 27)));
    assert!(msg::mac_addr_cfm(&[0; 5]).is_err());
    assert!(msg::add_if_cfm(&[0]).is_err());
    assert!(msg::fw_version_cfm(&[64]).is_err(), "longer than its 63 bytes");
    assert!(msg::fw_version_cfm(&[5, b'a', b'b']).is_err(), "longer than the message");
    assert_eq!(msg::fw_version_cfm(&[2, b'o', b'k', 0]).unwrap(), b"ok");
    assert!(msg::connect_ind(&[0; 835]).is_err());
    let mut ind = vec![0u8; msg::CONNECT_IND_PARAM];
    ind[14..16].copy_from_slice(&700u16.to_le_bytes());
    ind[16..18].copy_from_slice(&101u16.to_le_bytes());
    assert!(msg::connect_ind(&ind).is_err(), "association elements past their 800 bytes");
    ind[16..18].copy_from_slice(&100u16.to_le_bytes());
    ind[2..8].copy_from_slice(&[1, 2, 3, 4, 5, 6]);
    ind[10] = 3;
    ind[824..826].copy_from_slice(&2437u16.to_le_bytes());
    let c = msg::connect_ind(&ind).unwrap();
    assert_eq!((c.status, c.bssid, c.ap, c.freq), (0, [1, 2, 3, 4, 5, 6], 3, 2437));
    assert_eq!(msg::disconnect_ind(&[3, 0, 0]), Ok((3, 0)));
}

#[test]
fn a_call_takes_its_confirm_and_hands_on_the_rest_in_order() {
    let (mut ctl, fw) = control();
    fw.borrow_mut().before.insert(msg::DBG_MEM_READ_REQ, vec![
        e2a(msg::DBG_MEM_WRITE_CFM, &[0; 8]), cfg_record(bus::TYPE_PRINT, b"rom"), e2a(msg::DBG_ERROR_IND, &[1, 0, 0, 0]),
    ]);
    fw.borrow_mut().after.insert(msg::DBG_MEM_READ_REQ, vec![e2a(msg::DBG_MEM_READ_CFM, &[0xEE; 8])]);
    let mut seen = Vec::new();
    let mut cfm = [0u8; 8];
    let n = ctl.call(msg::DBG_MEM_READ_REQ, &msg::mem_read(fw::CHIP_ID_ADDR), &mut cfm, &mut |r| seen.push(format!("{r:?}"))).unwrap();
    assert_eq!(n, 8);
    assert_eq!(msg::mem_read_cfm(&cfm), Ok((fw::CHIP_ID_ADDR, 0x0007_1234)));
    // A stale confirm of another id, the text, the indication before; a second confirm of the same id after it.
    assert_eq!(seen.len(), 4);
    assert!(seen[0].contains("Message") && seen[1].contains("Print") && seen[2].contains("Message") && seen[3].contains("Message"));
    // A confirm longer than its buffer gives what fits and says how long it was.
    let mut short = [0u8; 4];
    assert_eq!(ctl.call(msg::DBG_MEM_READ_REQ, &msg::mem_read(fw::SUBREV_ADDR), &mut short, &mut |_| {}), Ok(8));
    assert_eq!(short, fw::SUBREV_ADDR.to_le_bytes());
    assert_eq!(ctl.counts.sent, 2);
}

#[test]
fn a_call_without_its_confirm_ends_at_six_seconds() {
    let (mut ctl, fw) = control();
    fw.borrow_mut().silent.insert(msg::MM_RESET_REQ);
    let start = ctl.sdio.now;
    assert_eq!(ctl.call(msg::MM_RESET_REQ, &[], &mut [], &mut |_| {}), Err(Error::Timeout(msg::MM_RESET_REQ)));
    let spent = ctl.sdio.now - start;
    assert!((msg::CONFIRM_NS..msg::CONFIRM_NS + 1_000_000).contains(&spent));
    assert_eq!(ctl.call(msg::SCANU_RESULT_IND, &[], &mut [], &mut |_| {}), Err(Error::Record(Bad::Field("request without confirm", 0x1004))));
}

#[test]
fn a_malformed_record_ends_the_call_with_its_fault() {
    let (mut ctl, fw) = control();
    let mut bad = e2a(msg::DBG_MEM_WRITE_CFM, &[0; 8]);
    bad[..2].copy_from_slice(&[0xF0, 0x0F]); // claims 4080 bytes, past the 512-byte read
    fw.borrow_mut().before.insert(msg::DBG_MEM_WRITE_REQ, vec![e2a(msg::DBG_ERROR_IND, &[]), bad]);
    let mut seen = 0;
    let r = ctl.call(msg::DBG_MEM_WRITE_REQ, &msg::mem_write(0, 0), &mut [], &mut |_| seen += 1);
    assert_eq!(r, Err(Error::Record(Bad::Overrun(16, 4080))));
    assert_eq!((seen, ctl.counts.bad), (1, 1));
}

// ---- the firmware load ----

// Made-up images: a table with an information entry naming the images' addresses and one extra patch, a trap entry, the
// Bluetooth mode, a power-on entry and a version entry.
fn table_bytes(ext: bool) -> Vec<u8> {
    let mut t = b"AICBT_PT_TAG\0\0\0\0".to_vec();
    let mut entry = |name: &str, kind: u32, pairs: &[(u32, u32)]| {
        let mut n = [0u8; 16];
        n[..name.len()].copy_from_slice(name.as_bytes());
        t.extend_from_slice(&n);
        t.extend_from_slice(&kind.to_le_bytes());
        t.extend_from_slice(&(pairs.len() as u32).to_le_bytes());
        for &(a, v) in pairs { t.extend_from_slice(&a.to_le_bytes()); t.extend_from_slice(&v.to_le_bytes()); }
    };
    let mut inf = vec![(0x0016_0000, 0x0020_2000), (0x0016_0004, 0x0020_C000), (0x0016_0008, 0x1), (0x0016_000C, 0x2)];
    if ext { inf.push((0x0016_0010, 1)); inf.push((3, 0x0021_0000)); }
    entry("AICBT_PT_INF", fw::KIND_INF, &inf);
    entry("AICBT_PT_TRAP", fw::KIND_TRAP, &[(0x0040_0000, 0xAAAA), (0x0040_0004, 0xBBBB)]);
    entry("AICBT_PT_BTMODE", fw::KIND_BTMODE, &(0..9).map(|k| (0x0050_0000 + 4 * k, 0xDEAD)).collect::<Vec<_>>());
    entry("AICBT_PT_PWRON", fw::KIND_PWRON, &[(0x0060_0000, 1)]);
    entry("AICBT_PT_VER", fw::KIND_VER, &[(0x5645_5220, 0x312E_3020)]);
    t
}

fn image(size: usize, seed: u8) -> Vec<u8> { (0..size).map(|k| (k as u8).wrapping_mul(31).wrapping_add(seed)).collect() }

#[derive(Default)]
struct Images { files: HashMap<String, Vec<u8>>, reads: Vec<(String, usize, usize)>, fail_read: bool }
impl fw::Files for Images {
    fn size(&mut self, name: &str) -> Option<usize> { self.files.get(name).map(|f| f.len()) }
    fn read(&mut self, name: &str, offset: usize, out: &mut [u8]) -> bool {
        self.reads.push((name.to_string(), offset, out.len()));
        if self.fail_read { return false; }
        let Some(f) = self.files.get(name) else { return false };
        if offset + out.len() > f.len() { return false; }
        out.copy_from_slice(&f[offset..offset + out.len()]);
        true
    }
}

fn images(ext: bool) -> Images {
    let mut files = HashMap::new();
    files.insert("aic8800d80/fw_patch_table_8800d80_u02.bin".into(), table_bytes(ext));
    files.insert("aic8800d80/fw_adid_8800d80_u02.bin".into(), image(1500, 1));
    files.insert("aic8800d80/fw_patch_8800d80_u02.bin".into(), image(2048, 2));
    files.insert("aic8800d80/fw_patch_8800d80_u02_ext3.bin".into(), image(10, 3));
    files.insert("aic8800d80/fmacfw_8800d80_u02.bin".into(), image(5 * 1024 + 7, 4));
    Images { files, ..Default::default() }
}

fn run_load(ctl: &mut msg::Control<Direct>, files: &mut Images, options: &fw::Options) -> (Result<fw::Booted, fw::LoadError<Crc>>, Vec<String>) {
    let mut log = Vec::new();
    let mut table = [0u8; 4096];
    let r = fw::load(ctl, files, options, &mut table, &mut |step| log.push(format!("{step:?}")));
    (r, log)
}

#[test]
fn chip_words_pick_the_revision_and_the_files() {
    let c = fw::chip(0x0007_1234, 0x820).unwrap();
    assert_eq!(c, fw::Chip { rev: 7, subrev: 0x82, h: false });
    assert_eq!(fw::firmware(c).wifi, "aic8800d80/fmacfw_8800d80_u02.bin");
    assert_eq!(fw::bt_addresses(c), (fw::ADID_U02, fw::PATCH_U02));
    let h = fw::chip(0x00C3_0000, 0).unwrap();
    assert!(h.h);
    assert_eq!(fw::firmware(h).wifi, "aic8800d80/fmacfw_8800d80_h_u02.bin");
    assert_eq!(fw::firmware(h).table, "aic8800d80/fw_patch_table_8800d80_u02.bin");
    let u01 = fw::chip(0x0001_0000, 0).unwrap();
    assert_eq!((fw::firmware(u01).wifi, fw::firmware(u01).ext), ("aic8800d80/fmacfw_8800d80.bin", None));
    assert_eq!(fw::bt_addresses(u01), (fw::ADID_U01, fw::PATCH_U01));
    for id in [0x0000_0000, 0x0002_0000, 0x0004_0000, 0x003F_0000] { assert!(fw::chip(id, 0).is_err(), "{id:#x}"); }
}

#[test]
fn images_go_in_1024_byte_chunks_the_last_the_rest() {
    let list = |size| fw::chunks(0x0012_0000, size).collect::<Vec<_>>();
    assert!(list(0).is_empty());
    assert_eq!(list(1), [(0x0012_0000, 0..1)]);
    assert_eq!(list(1024), [(0x0012_0000, 0..1024)]);
    assert_eq!(list(1025), [(0x0012_0000, 0..1024), (0x0012_0400, 1024..1025)]);
    assert_eq!(list(2048), [(0x0012_0000, 0..1024), (0x0012_0400, 1024..2048)]);
}

#[test]
fn the_patch_table_is_bounded_and_its_information_read_as_aicbsp_does() {
    let t = table_bytes(true);
    let table = fw::table(&t).unwrap();
    assert_eq!(table.entries, 5);
    let info = fw::patch_info(&table, fw::ADID_U02, fw::PATCH_U02).unwrap();
    assert_eq!((info.adid, info.patch, info.ext_count, info.ext[0]), (0x0020_2000, 0x0020_C000, 1, (3, 0x0021_0000)));
    let t = table_bytes(false);
    let info = fw::patch_info(&fw::table(&t).unwrap(), 1, 2).unwrap();
    assert_eq!((info.adid, info.patch, info.ext_count), (0x0020_2000, 0x0020_C000, 0));
    assert!(fw::table(b"AICBT_PT_TAX\0\0\0\0").is_err());
    assert!(fw::table(b"short").is_err());
    let mut cut = table_bytes(false);
    cut.truncate(cut.len() - 3);
    assert!(matches!(fw::table(&cut), Err(Bad::Overrun(..))));
    let mut huge = b"AICBT_PT_TAG\0\0\0\0".to_vec();
    huge.extend_from_slice(&[0; 16]);
    huge.extend_from_slice(&0u32.to_le_bytes());
    huge.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(fw::table(&huge).is_err(), "a count past any table");
    // An extra-patch count past the entry's pairs.
    let mut t = b"AICBT_PT_TAG\0\0\0\0".to_vec();
    t.extend_from_slice(&[0; 16]);
    t.extend_from_slice(&0u32.to_le_bytes());
    t.extend_from_slice(&5u32.to_le_bytes());
    for k in 0..5u32 { t.extend_from_slice(&k.to_le_bytes()); t.extend_from_slice(&(if k == 4 { 3 } else { k }).to_le_bytes()); }
    assert!(fw::patch_info(&fw::table(&t).unwrap(), 0, 0).is_err());
    // No information entry first: the defaults stand.
    let mut t = b"AICBT_PT_TAG\0\0\0\0".to_vec();
    t.extend_from_slice(&[0; 16]);
    t.extend_from_slice(&fw::KIND_TRAP.to_le_bytes());
    t.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(fw::patch_info(&fw::table(&t).unwrap(), 7, 8).unwrap().adid, 7);
}

#[test]
fn the_load_follows_aicbsp_step_by_step_and_the_images_land_whole() {
    let (mut ctl, fwm) = control();
    let mut files = images(true);
    let (r, log) = run_load(&mut ctl, &mut files, &fw::Options::DEFAULT);
    let booted = r.unwrap();
    assert_eq!(booted.chip, fw::Chip { rev: 7, subrev: 0x82, h: false });
    assert_eq!((booted.version, booted.boot_status, booted.bound), (0x0609_0200, 0x42, false));
    let m = fwm.borrow();
    // Every image byte at its address, through block writes only.
    for (name, address) in [
        ("aic8800d80/fw_adid_8800d80_u02.bin", 0x0020_2000), ("aic8800d80/fw_patch_8800d80_u02.bin", 0x0020_C000),
        ("aic8800d80/fw_patch_8800d80_u02_ext3.bin", 0x0021_0000), ("aic8800d80/fmacfw_8800d80_u02.bin", fw::RAM_FMAC_FW),
    ] {
        let bytes = &files.files[name];
        assert!(bytes.iter().enumerate().all(|(k, b)| m.mem.get(&(address + k as u32)) == Some(b)), "{name}");
    }
    let ids: Vec<u16> = m.requests.iter().map(|r| r.0).collect();
    let blocks = |from: usize| ids[from..].iter().take_while(|&&i| i == msg::DBG_MEM_BLOCK_WRITE_REQ).count();
    // The first write, the two identity reads, then 2 + 2 + 1 block writes of the Bluetooth images.
    assert_eq!(ids[..3], [msg::DBG_MEM_WRITE_REQ, msg::DBG_MEM_READ_REQ, msg::DBG_MEM_READ_REQ]);
    assert_eq!(m.requests[1].1, fw::CHIP_ID_ADDR.to_le_bytes());
    assert_eq!(m.requests[2].1, fw::SUBREV_ADDR.to_le_bytes());
    assert_eq!(blocks(3), 5);
    // The table's writes: the information's six pairs, the trap's two, the mode's nine with aicbsp's values, the
    // power-on's one; the version entry is not written.
    let expected_table: Vec<(u32, u32)> = [
        vec![(0x0016_0000, 0x0020_2000), (0x0016_0004, 0x0020_C000), (0x0016_0008, 1), (0x0016_000C, 2), (0x0016_0010, 1), (3, 0x0021_0000)],
        vec![(0x0040_0000, 0xAAAA), (0x0040_0004, 0xBBBB)],
        [1, 0xFFFF_FFFF, 0, 5, 2, 1_500_000, 1, 1, 0x6F2F].iter().enumerate().map(|(k, &v)| (0x0050_0000 + 4 * k as u32, v)).collect(),
        vec![(0x0060_0000, 1)],
    ].concat();
    let first = (fw::FIRST_WRITE.0, fw::FIRST_WRITE.1);
    assert_eq!(m.words[0], first);
    assert_eq!(m.words[1..1 + expected_table.len()], expected_table[..]);
    let at = 3 + 5 + expected_table.len();
    assert_eq!(blocks(at), 6, "5 KiB and 7 bytes in six writes");
    let rest = &m.words[1 + expected_table.len()..];
    let (config, area, buffer) = (0x0018_0000, 0x0018_8000, 0x0018_9000);
    assert_eq!(rest, [
        (area, fw::PATCH_MAGIC), (area + 8, fw::PATCH_MAGIC_2), (area + 4, buffer), (area + 12, 1),
        (buffer, config + 0x170), (buffer + 4, 0x0100_000A),
        (area + 48, 0), (area + 52, 0), (area + 56, 0), (area + 60, 0),
    ]);
    let reads: Vec<u32> = m.requests.iter().filter(|r| r.0 == msg::DBG_MEM_READ_REQ).map(|r| msg::u32_at(&r.1, 0)).collect();
    assert_eq!(reads, [fw::CHIP_ID_ADDR, fw::SUBREV_ADDR, fw::PATCH_CONFIG_PTR, fw::PATCH_STRUCT_PTR, fw::VERSION_ADDR, fw::PATCH_BUFFER_PTR]);
    assert_eq!(*ids.last().unwrap(), msg::DBG_START_APP_REQ);
    assert_eq!(m.started, Some((fw::RAM_FMAC_FW, 1)));
    assert_eq!(m.writes.last(), Some(&(1, bus::INTR_TO_DEVICE, bus::HOST_READY)));
    // Every frame a whole number of blocks, a block write's always three.
    assert!(m.frames.iter().all(|f| f.len() % 512 == 0));
    assert!(m.frames.iter().zip(&m.requests).filter(|(_, r)| r.0 == msg::DBG_MEM_BLOCK_WRITE_REQ).all(|(f, _)| f.len() == 1536));
    assert!(log.iter().any(|l| l.starts_with("Chip(")) && log.last().unwrap() == "Ready");
    // The images are read a chunk at a time, never whole.
    assert!(files.reads.iter().filter(|r| !r.0.contains("table")).all(|r| r.2 <= 1024));
}

#[test]
fn an_older_image_takes_the_fixed_patch_buffer() {
    let (mut ctl, fwm) = control();
    fwm.borrow_mut().preset.insert(fw::VERSION_ADDR, 0x0609_0100);
    let (r, _) = run_load(&mut ctl, &mut images(false), &fw::Options::DEFAULT);
    assert!(r.is_ok());
    let m = fwm.borrow();
    assert!(!m.requests.iter().any(|r| r.0 == msg::DBG_MEM_READ_REQ && msg::u32_at(&r.1, 0) == fw::PATCH_BUFFER_PTR));
    assert!(m.words.contains(&(0x0018_8000 + 4, fw::PATCH_BUFFER_OLD)));
    assert!(m.words.contains(&(fw::PATCH_BUFFER_OLD, 0x0018_0170)));
}

#[test]
fn a_binding_is_answered_by_the_hook_or_the_load_refused() {
    let ask = [0x11u8; 16];
    let hook = |data: &[u8; 16]| Some(data.map(|b| b ^ 0xFF));
    let (mut ctl, fwm) = control();
    fwm.borrow_mut().binding_ind = Some(ask);
    let options = fw::Options { binding: Some(&hook), ..fw::Options::DEFAULT };
    let (r, _) = run_load(&mut ctl, &mut images(false), &options);
    assert!(r.unwrap().bound);
    let m = fwm.borrow();
    let (id, param) = m.requests.last().unwrap();
    assert_eq!((*id, &param[..]), (msg::DBG_BINDING_REQ, &[0xEEu8; 16][..]));
    drop(m);
    let (mut ctl, fwm) = control();
    fwm.borrow_mut().binding_ind = Some(ask);
    let (r, _) = run_load(&mut ctl, &mut images(false), &fw::Options::DEFAULT);
    assert_eq!(r, Err(fw::LoadError::Binding(None)));
    assert!(fwm.borrow().writes.iter().all(|w| w.1 != bus::INTR_TO_DEVICE), "no host-ready word after a refusal");
    let (mut ctl, fwm) = control();
    fwm.borrow_mut().binding_ind = Some(ask);
    fwm.borrow_mut().binding_status = 3;
    let (r, _) = run_load(&mut ctl, &mut images(false), &options);
    assert_eq!(r, Err(fw::LoadError::Binding(Some(3))));
}

#[test]
fn a_missing_file_an_unknown_chip_or_a_silent_rom_stop_the_load() {
    let (mut ctl, _) = control();
    let mut files = images(false);
    files.files.remove("aic8800d80/fmacfw_8800d80_u02.bin");
    assert_eq!(run_load(&mut ctl, &mut files, &fw::Options::DEFAULT).0, Err(fw::LoadError::Missing(fw::Missing::Wifi)));
    let (mut ctl, _) = control();
    let mut files = images(true);
    files.files.remove("aic8800d80/fw_patch_8800d80_u02_ext3.bin");
    assert_eq!(run_load(&mut ctl, &mut files, &fw::Options::DEFAULT).0, Err(fw::LoadError::Missing(fw::Missing::Ext(3))));
    let (mut ctl, _) = control();
    let mut files = images(false);
    files.fail_read = true;
    assert_eq!(run_load(&mut ctl, &mut files, &fw::Options::DEFAULT).0, Err(fw::LoadError::Missing(fw::Missing::Read(0))));
    let (mut ctl, fwm) = control();
    fwm.borrow_mut().preset.insert(fw::CHIP_ID_ADDR, 0x0005_0000);
    assert!(matches!(run_load(&mut ctl, &mut images(false), &fw::Options::DEFAULT).0, Err(fw::LoadError::Chip(_))));
    assert_eq!(fwm.borrow().requests.len(), 3, "nothing written past the identity");
    let (mut ctl, fwm) = control();
    fwm.borrow_mut().silent.insert(msg::DBG_MEM_BLOCK_WRITE_REQ);
    let (r, _) = run_load(&mut ctl, &mut images(false), &fw::Options::DEFAULT);
    assert_eq!(r, Err(fw::LoadError::Bus(Error::Timeout(msg::DBG_MEM_BLOCK_WRITE_REQ))));
    assert_eq!(fwm.borrow().requests.iter().filter(|r| r.0 == msg::DBG_MEM_BLOCK_WRITE_REQ).count(), 1, "no write after the unanswered one");
    // A BTMODE entry too short for aicbsp's nine values is refused before any table write.
    let (mut ctl, fwm) = control();
    let mut files = images(false);
    let mut t = b"AICBT_PT_TAG\0\0\0\0".to_vec();
    t.extend_from_slice(&[0; 16]);
    t.extend_from_slice(&fw::KIND_BTMODE.to_le_bytes());
    t.extend_from_slice(&2u32.to_le_bytes());
    t.extend_from_slice(&[0; 16]);
    files.files.insert("aic8800d80/fw_patch_table_8800d80_u02.bin".into(), t);
    assert!(matches!(run_load(&mut ctl, &mut files, &fw::Options::DEFAULT).0, Err(fw::LoadError::Table(_))));
    assert_eq!(fwm.borrow().words.len(), 1);
}

// ---- the radio's start ----

#[test]
fn the_radio_starts_in_aic8800_fdrv_s_order() {
    let (mut ctl, fwm) = control();
    let mut two = [msg::Channel::default(); 14];
    let mut five = [msg::Channel::default(); 28];
    let n2 = fw::channels(&fw::CHANNELS_2G4, 20, &mut two);
    let n5 = fw::channels(&fw::CHANNELS_5G, 20, &mut five);
    let config = fw::RadioConfig { tx_power: msg::TxPower::DEFAULT, xtal: None, me: msg::MeConfig::PLAIN, two: &two[..n2], five: &five[..n5], mac: None, coex: true };
    let mut stray = 0;
    let radio = fw::start(&mut ctl, &config, &mut stray).unwrap();
    assert_eq!((radio.five_ghz, radio.vendor_info, &radio.version[..radio.version_len]), (true, 0x20, &b"made-up 1.0"[..]));
    assert_eq!((radio.mac, radio.vif, radio.calib, radio.lmac.max_vif, radio.awake), ([0x02, 0xA1, 0xC8, 0, 0, 1], 0, [0x10, 0x20, 0x30, 0x40], 4, true));
    let m = fwm.borrow();
    let ids: Vec<u16> = m.requests.iter().map(|r| r.0).collect();
    assert_eq!(ids, [
        msg::MM_SET_STACK_START_REQ, msg::MM_GET_FW_VERSION_REQ, msg::MM_SET_TXPWR_IDX_LVL_REQ, msg::MM_SET_RF_CALIB_REQ,
        msg::MM_GET_MAC_ADDR_REQ, msg::MM_RESET_REQ, msg::MM_VERSION_REQ, msg::ME_CONFIG_REQ, msg::ME_CHAN_CONFIG_REQ,
        msg::MM_START_REQ, msg::MM_SET_COEX_REQ, msg::MM_ADD_IF_REQ,
    ]);
    let param = |id| &m.requests.iter().find(|r| r.0 == id).unwrap().1;
    assert_eq!(param(msg::MM_SET_STACK_START_REQ)[..], [1, 0, 0x20, 0]);
    assert_eq!(param(msg::MM_GET_FW_VERSION_REQ)[..], [0]);
    let p = param(msg::MM_SET_TXPWR_IDX_LVL_REQ);
    assert_eq!((p.len(), p[0], p[1], p[35], p[39]), (69, 1, 20, 0x80, 20));
    let p = param(msg::MM_SET_RF_CALIB_REQ);
    assert_eq!((p.len(), msg::u32_at(p, 0), msg::u32_at(p, 4), msg::u32_at(p, 8), msg::u32_at(p, 16)), (24, 0x0F8F, 0x0F0F, 0x0C34_C008, 0x0026_4203));
    let p = param(msg::ME_CONFIG_REQ);
    assert_eq!((p.len(), msg::u16_at(p, 0), p[3], msg::u16_at(p, 100), p[102], p[103], p[104], p[105], p[107], p[108]), (112, 0x21, 0xFF, 1000, 0, 1, 0, 0, 0, 1));
    let p = param(msg::ME_CHAN_CONFIG_REQ);
    assert_eq!((p.len(), p[252], p[253]), (254, 13, 25));
    assert_eq!(msg::Channel::get(&p[0..6]), msg::Channel { freq: 2412, band: 0, flags: 0, tx_power: 20 });
    assert_eq!(msg::Channel::get(&p[84..90]), msg::Channel { freq: 5180, band: 1, flags: 0, tx_power: 20 });
    assert_eq!(msg::Channel::get(&p[84 + 6 * 24..]), msg::Channel { freq: 5825, band: 1, flags: 0, tx_power: 20 });
    let p = param(msg::MM_START_REQ);
    assert_eq!((p.len(), msg::u32_at(p, 64), msg::u16_at(p, 68)), (72, 300, 20));
    assert_eq!(param(msg::MM_SET_COEX_REQ)[..4], [1, 0, 1, 0]);
    assert_eq!(param(msg::MM_ADD_IF_REQ)[..], [0, 0, 0x02, 0xA1, 0xC8, 0, 0, 1, 0, 0]);
    assert_eq!(m.writes[..2], [(1, bus::BYTEMODE_ENABLE, 1), (1, bus::INTR_TO_DEVICE, bus::WAKE)]);
}

#[test]
fn the_start_sets_function_1_up_again_as_fdrv_s_probe_and_says_each_stage() {
    let config = fw::RadioConfig { tx_power: msg::TxPower { enable: false, ..msg::TxPower::DEFAULT }, xtal: None, me: msg::MeConfig::PLAIN, two: &[], five: &[], mac: None, coex: false };
    // Answered: blocks and enable first, then byte mode off and the wake word, the sleep register, the interrupts and the
    // wake word again, all before the first request.
    let (mut ctl, fwm) = control();
    let (mut stages, mut sent) = (Vec::new(), Vec::new());
    let mut stray = 0;
    let watch = fwm.clone();
    fw::start_observed(&mut ctl, &config, &mut stray, &mut |_, stage| { stages.push(stage); sent.push(watch.borrow().requests.len()); }).unwrap();
    assert_eq!(stages, [fw::Stage::Enabled, fw::Stage::Woken(bus::AWAKE), fw::Stage::Ready(None), fw::Stage::First(true)]);
    assert_eq!(sent, [0, 0, 0, 1], "every stage before the first request is seen before it is sent");
    assert_eq!(ctl.sdio.ops[..3], ["block", "enable", "f1"]);
    let m = fwm.borrow();
    assert_eq!(m.writes[..2], [(1, bus::BYTEMODE_ENABLE, bus::NO_BYTE_MODE), (1, bus::INTR_TO_DEVICE, bus::WAKE)]);
    let wakes: Vec<usize> = m.writes.iter().enumerate().filter(|w| *w.1 == (1, bus::INTR_TO_DEVICE, bus::WAKE)).map(|w| w.0).collect();
    let interrupts = m.writes.iter().position(|w| *w == (1, bus::INTR_ENABLE, bus::INTERRUPTS)).unwrap();
    assert_eq!(wakes.len(), 2, "the probe's wake word and the power control's");
    assert!(wakes[1] > interrupts, "the second after the interrupts");
    drop(m);
    // Unanswered: the stage says so, and the start ends with the request's timeout.
    let (mut ctl, fwm) = control();
    fwm.borrow_mut().silent.insert(msg::MM_SET_STACK_START_REQ);
    let mut stages = Vec::new();
    let r = fw::start_observed(&mut ctl, &config, &mut stray, &mut |_, stage| stages.push(stage));
    assert_eq!(r, Err(fw::StartError::Bus(Error::Timeout(msg::MM_SET_STACK_START_REQ))));
    assert_eq!(stages.last(), Some(&fw::Stage::First(false)));
    assert_eq!(fwm.borrow().requests.len(), 1, "nothing after the unanswered request");
}

#[test]
fn the_start_takes_the_board_s_mac_and_refuses_an_interface_the_firmware_refused() {
    let (mut ctl, fwm) = control();
    fwm.borrow_mut().answers.insert(msg::MM_ADD_IF_REQ, vec![5, 0]);
    fwm.borrow_mut().awake_after = u32::MAX;
    let mac = [0x0A, 1, 2, 3, 4, 5];
    let config = fw::RadioConfig { tx_power: msg::TxPower { enable: false, ..msg::TxPower::DEFAULT }, xtal: Some((24, 31)), me: msg::MeConfig::PLAIN, two: &[], five: &[], mac: Some(mac), coex: false };
    let mut stray = 0;
    assert_eq!(fw::start(&mut ctl, &config, &mut stray), Err(fw::StartError::Interface(5)));
    let m = fwm.borrow();
    assert!(!m.requests.iter().any(|r| r.0 == msg::MM_SET_TXPWR_IDX_LVL_REQ || r.0 == msg::MM_SET_COEX_REQ));
    let calib = &m.requests.iter().find(|r| r.0 == msg::MM_SET_RF_CALIB_REQ).unwrap().1;
    assert_eq!(calib[20..22], [24, 31]);
    assert_eq!(m.requests.last().unwrap().1[2..8], mac);
}

// ---- requests of the join, checked against the structures' offsets ----

#[test]
fn join_requests_sit_at_the_structures_offsets() {
    let ies = [0x30, 0x14, 1, 0];
    let c = msg::Connect {
        ssid: b"made-up", bssid: [1, 2, 3, 4, 5, 6], channel: msg::Channel { freq: 2437, band: 0, flags: 0, tx_power: 0 },
        flags: msg::CONTROL_PORT_HOST | msg::WPA_WPA2_IN_USE, ethertype: msg::ETHERTYPE_EAPOL, ies: &ies, listen_interval: 0,
        dont_wait_bcmc: false, auth: msg::AUTH_OPEN, uapsd_queues: 1, vif: 2,
    };
    let p = msg::connect(&c).unwrap();
    assert_eq!((p[0], &p[1..8], &p[34..40]), (7, &b"made-up"[..], &[1u8, 2, 3, 4, 5, 6][..]));
    assert_eq!((msg::u16_at(&p, 40), msg::u32_at(&p, 48), msg::u16_at(&p, 52), msg::u16_at(&p, 54), p[60], p[61]), (2437, 9, 0x888E, 4, 1, 2));
    assert_eq!(p[64..68], ies);
    assert!(msg::connect(&msg::Connect { ssid: &[0; 33], ..c }).is_err());
    let long = [0u8; 257];
    assert!(msg::connect(&msg::Connect { ies: &long, ..c }).is_err());
    let k = msg::key_add(1, 0, true, 0, msg::CIPHER_CCMP, &[7; 16]).unwrap();
    assert_eq!((k[0], k[1], k[4], &k[8..24], k[40], k[41], k[43]), (0, 0, 16, &[7u8; 16][..], 2, 1, 1));
    let g = msg::key_add(1, 0xFF, false, 2, msg::CIPHER_TKIP, &[9; 32]).unwrap();
    assert_eq!((g[0], g[1], g[4], g[40], g[43]), (2, 0xFF, 32, 1, 0));
    assert!(msg::key_add(1, 0, true, 0, 2, &[0; 33]).is_err());
    assert_eq!(msg::disconnect(3, 1), [3, 0, 1, 0]);
    assert_eq!(msg::control_port(4, true), [4, 1]);
    assert!(msg::chan_config(&[msg::Channel::default(); 15], &[]).is_err());
    assert!(msg::chan_config(&[], &[msg::Channel::default(); 29]).is_err());
}

// ---- the scan ----

// A made-up beacon (or probe response) from `bssid` with its elements.
fn beacon(subtype: u8, bssid: [u8; 6], capability: u16, elements: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut f = vec![subtype << 4, 0, 0, 0];
    f.extend_from_slice(&[0xFF; 6]);
    f.extend_from_slice(&bssid);
    f.extend_from_slice(&bssid);
    f.extend_from_slice(&[0, 0]);
    f.extend_from_slice(&[0; 8]);
    f.extend_from_slice(&100u16.to_le_bytes());
    f.extend_from_slice(&capability.to_le_bytes());
    for (id, body) in elements { f.push(*id); f.push(body.len() as u8); f.extend_from_slice(body); }
    f
}

fn result_ind(frame: &[u8], freq: u16, band: u8, rssi: i8) -> Vec<u8> {
    let mut p = (frame.len() as u16).to_le_bytes().to_vec();
    p.extend_from_slice(&0x0080u16.to_le_bytes());
    p.extend_from_slice(&freq.to_le_bytes());
    p.extend_from_slice(&[band, 0xFF, 0, rssi as u8, 0, 0]);
    p.extend_from_slice(frame);
    p
}

#[test]
fn a_scan_request_names_channels_ssids_and_the_broadcast_bssid() {
    let mut list = [msg::Channel::default(); 42];
    let numbers: Vec<u8> = fw::CHANNELS_2G4.iter().chain(&fw::CHANNELS_5G).copied().collect();
    let n = fw::channels(&numbers, 30, &mut list);
    assert_eq!(n, 38);
    let p = scan::start(0, &list[..n], &[], false).unwrap();
    assert_eq!(msg::Channel::get(&p[6 * 37..]), msg::Channel { freq: 5825, band: 1, flags: 0, tx_power: 30 });
    assert_eq!((&p[352..358], p[366], p[367], p[368], p[369], msg::u32_at(&p, 372)), (&[0xFFu8; 6][..], 0, 38, 0, 0, 0));
    let p = scan::start(1, &list[..1], &[b"net", b"other"], true).unwrap();
    assert_eq!((p[252], &p[253..256], p[285], &p[286..291], p[366], p[368], p[369]), (3, &b"net"[..], 5, &b"other"[..], 1, 2, 1));
    assert!(scan::start(0, &[], &[], false).is_err());
    assert!(scan::start(0, &[msg::Channel::default(); 43], &[], false).is_err());
    assert!(scan::start(0, &list[..1], &[b"a", b"b", b"c", b"d"], false).is_err());
    assert!(scan::start(0, &list[..1], &[&[0; 33]], false).is_err());
    assert_eq!(scan::done(&[0, 0, 12]), Ok((0, 0, 12)));
    assert!(scan::done(&[0, 0]).is_err());
}

#[test]
fn a_scan_result_gives_the_network_as_wlanfm_hears_it() {
    let rsn = vec![1, 0, 0, 0x0F, 0xAC, 4, 1, 0, 0, 0x0F, 0xAC, 4, 1, 0, 0, 0x0F, 0xAC, 2, 0, 0];
    let wpa = vec![0x00, 0x50, 0xF2, 0x01, 1, 0];
    let other_vendor = vec![0x00, 0x50, 0xF2, 0x02, 1];
    let frame = beacon(8, [0x02, 0, 0, 0, 0, 7], 0x0411, &[
        (0, b"made-up net".to_vec()), (1, vec![0x82, 0x84]), (3, vec![6]), (221, other_vendor), (48, rsn.clone()), (221, wpa.clone()),
    ]);
    let p = result_ind(&frame, 2432, 0, -61);
    let h = scan::result(&p).unwrap();
    assert_eq!((h.bssid, h.ssid, h.channel, h.freq, h.signal(), h.privacy(), h.probe), ([2, 0, 0, 0, 0, 7], &b"made-up net"[..], 6, 2432, 61, true, false));
    assert_eq!(h.rsn, &[&[48u8, rsn.len() as u8][..], &rsn].concat()[..]);
    assert_eq!(h.wpa, &[&[221u8, 6][..], &wpa].concat()[..]);
    assert_eq!(h.bssid64(), 0x0200_0000_0007);
    // An open network's probe response on 5 GHz: the channel from the frequency.
    let frame = beacon(5, [0x02, 0, 0, 0, 0, 8], 0x0001, &[(0, b"open".to_vec())]);
    let p = result_ind(&frame, 5745, 1, 0);
    let h = scan::result(&p).unwrap();
    assert_eq!((h.channel, h.privacy(), h.signal(), h.probe, h.rsn.len(), h.wpa.len()), (149, false, 0, true, 0, 0));
    // An element that runs past the frame ends the walk; the ones before it stay.
    let mut frame = beacon(8, [2, 0, 0, 0, 0, 9], 0, &[(0, b"cut".to_vec())]);
    frame.extend_from_slice(&[48, 20, 1, 0]);
    let p = result_ind(&frame, 2412, 0, -40);
    let h = scan::result(&p).unwrap();
    assert_eq!((h.ssid, h.rsn.len()), (&b"cut"[..], 0));
    // Refused: short parameters, a frame past them, a frame too short, a frame of another kind.
    assert!(scan::result(&[0; 11]).is_err());
    let mut p = result_ind(&beacon(8, [0; 6], 0, &[]), 2412, 0, -40);
    p[0] = 200;
    assert!(scan::result(&p).is_err());
    assert!(scan::result(&result_ind(&[0x80, 0, 0, 0], 2412, 0, -40)).is_err());
    assert!(scan::result(&result_ind(&beacon(4, [0; 6], 0, &[]), 2412, 0, -40)).is_err(), "a probe request");
    let mut data = beacon(8, [0; 6], 0, &[]);
    data[0] = 0x08;
    assert!(scan::result(&result_ind(&data, 2412, 0, -40)).is_err(), "a data frame");
}

#[test]
fn a_scan_runs_from_request_to_end_through_the_channel() {
    let (mut ctl, fwm) = control();
    let frame = beacon(8, [2, 0, 0, 0, 0, 1], 0x10, &[(0, b"one".to_vec())]);
    fwm.borrow_mut().after.insert(msg::SCANU_START_REQ, vec![
        e2a(msg::SCANU_RESULT_IND, &result_ind(&frame, 2412, 0, -50)), e2a(msg::SCANU_START_CFM, &[0, 0, 1]),
    ]);
    let channels = [msg::Channel { freq: 2412, band: 0, flags: 0, tx_power: 20 }];
    let mut heard = Vec::new();
    let mut ended = None;
    let mut cfm = [0u8; 3];
    ctl.call(msg::SCANU_START_REQ, &scan::start(0, &channels, &[], false).unwrap(), &mut cfm, &mut |r| {
        if let Record::Message(bytes) = r {
            let m = msg::message(bytes).unwrap();
            match m.id {
                msg::SCANU_RESULT_IND => heard.push(scan::result(m.param).unwrap().ssid.to_vec()),
                msg::SCANU_START_CFM => ended = Some(scan::done(m.param).unwrap()),
                _ => {}
            }
        }
    }).unwrap();
    assert_eq!((heard, ended), (vec![b"one".to_vec()], Some((0, 0, 1))));
}

// ---- through the Allwinner controller ----

struct F1(Rc<RefCell<Fw>>);
impl model::Function for F1 {
    fn read(&mut self, address: u32) -> u8 { self.0.borrow_mut().reg_read(address) }
    fn write(&mut self, address: u32, value: u8) { self.0.borrow_mut().reg_write(address, value) }
    fn read_bytes(&mut self, address: u32, incrementing: bool, out: &mut [u8]) {
        assert_eq!((address, incrementing), (bus::RD_FIFO, false));
        self.0.borrow_mut().fifo_read(out);
    }
    fn write_bytes(&mut self, address: u32, incrementing: bool, data: &[u8]) {
        assert_eq!((address, incrementing), (bus::WR_FIFO, false));
        self.0.borrow_mut().fifo_write(data);
    }
}
struct F2;
impl model::Function for F2 {
    fn read(&mut self, _: u32) -> u8 { panic!("function 2 is not used") }
    fn write(&mut self, _: u32, _: u8) { panic!("function 2 is not used") }
}

#[test]
fn the_same_exchange_runs_through_sunxi_mmc_s_sdio_and_the_controller() {
    let fwm = Rc::new(RefCell::new(Fw::new()));
    let card = model::Card::new(0xC8A1, 0x0082, vec![Box::new(F1(fwm.clone())), Box::new(F2)]);
    let mut host = model::host(card, model::Faults::default());
    sdio::init(&mut host, sdio::Clocks { ident: 65, data: 1 }, true).unwrap();
    bus::init(&mut host).unwrap();
    bus::wake(&mut host).unwrap();
    assert_eq!(host.bus.card.block_size(1), 512);
    assert_eq!((host.bus.card.cccr[0x02] & 2, host.bus.card.cccr[0xF2], host.bus.card.cccr[0x04]), (2, 0x7F, 0x07));
    host.bus.seen.clear();
    let mut ctl = msg::Control::new(host);
    let mut cfm = [0u8; 8];
    ctl.call(msg::DBG_MEM_READ_REQ, &msg::mem_read(fw::CHIP_ID_ADDR), &mut cfm, &mut |_| {}).unwrap();
    assert_eq!(msg::mem_read_cfm(&cfm), Ok((fw::CHIP_ID_ADDR, 0x0007_1234)));
    let param = msg::mem_block_write(0x0012_0000, &image(1024, 9)).unwrap();
    ctl.call(msg::DBG_MEM_BLOCK_WRITE_REQ, &param, &mut [], &mut |_| {}).unwrap();
    assert!((0..1024u32).all(|k| fwm.borrow().mem[&(0x0012_0000 + k)] == image(1024, 9)[k as usize]));
    // The FIFO's CMD53s: block mode, a fixed address, function 1: one block out, one in; three out, one in.
    let cmd53: Vec<(u32, u32)> = ctl.sdio.bus.seen.iter().filter(|c| c.index == 53).map(|c| (c.arg, c.blksz)).collect();
    let expect = |write: bool, address: u32, count: u16| (sdio::extended(write, 1, true, false, address, count), 512);
    assert_eq!(cmd53, [expect(true, bus::WR_FIFO, 1), expect(false, bus::RD_FIFO, 1), expect(true, bus::WR_FIFO, 3), expect(false, bus::RD_FIFO, 1)]);
}
