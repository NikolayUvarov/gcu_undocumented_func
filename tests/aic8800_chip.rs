// The AIC8800D80's function 1 as a model (205-DRV-0141), shared by tests/aic8800_proto_host.rs and aic8800's radio
// tests through include!: its v3 registers, its FIFOs, a boot ROM and a firmware that answer messages from tables, and
// data frames taken (a transmit confirm queued for one whose host id asks for it). Written from the same reading of
// Linux's aic8800 drivers as the code; nothing here is the chip's own behaviour (MC-12.1). The includer brings bus,
// msg and fw into scope, with Sdio, Rc, RefCell, HashMap, HashSet and VecDeque.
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
    // A request answered this many times, then left without a confirm.
    answers_left: HashMap<u16, u32>,
    // Transmit confirms sent this many times, then none.
    tx_confirms_left: u32,
    answers: HashMap<u16, Vec<u8>>,
    before: HashMap<u16, Vec<Vec<u8>>>,
    after: HashMap<u16, Vec<Vec<u8>>>,
    binding_ind: Option<[u8; 16]>,
    binding_status: u8,
    data: Vec<Vec<u8>>,
    // The status a transmit confirm carries (tx_done, acknowledged), and the confirms sent.
    tx_status: u32,
    // Answers given once each, in order, before `answers`.
    queued: HashMap<u16, VecDeque<Vec<u8>>>,
    tx_confirms: u32,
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
            silent: HashSet::new(), answers_left: HashMap::new(), tx_confirms_left: u32::MAX, answers: HashMap::new(), before: HashMap::new(), after: HashMap::new(), binding_ind: None,
            binding_status: 0, data: Vec::new(), tx_status: 0b1001, tx_confirms: 0, queued: HashMap::new(),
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
        if header[2] == bus::TYPE_DATA {
            self.data.push(data[..length].to_vec());
            // A host id with bit 31 asks for a transmit confirm: the status, then the id's index.
            let hostid = msg::u32_at(data, 8);
            if hostid & 1 << 31 != 0 && self.tx_confirms_left > 0 {
                self.tx_confirms_left -= 1;
                self.tx_confirms += 1;
                let body = [self.tx_status.to_le_bytes(), (hostid & 0x7FFF_FFFF).to_le_bytes()].concat();
                self.queue(vec![cfg_record(bus::TYPE_DATA_CFM, &body)]);
            }
            return;
        }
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
        if let Some(left) = self.answers_left.get_mut(&id) { if *left == 0 { return; } *left -= 1; }
        let answer = self.answer(id, &param);
        let Some(confirm) = msg::confirm_of(id) else { return };
        let mut records = self.before.remove(&id).unwrap_or_default();
        let given = self.queued.get_mut(&id).and_then(VecDeque::pop_front).or_else(|| self.answers.get(&id).cloned());
        records.push(e2a(confirm, &given.unwrap_or(answer)));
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

fn control() -> (msg::Control<'static, Direct>, Rc<RefCell<Fw>>) {
    let d = Direct::new();
    let fw = d.fw.clone();
    (msg::Control::new(d, Box::leak(vec![0; msg::RX_MAX].into_boxed_slice())), fw)
}
