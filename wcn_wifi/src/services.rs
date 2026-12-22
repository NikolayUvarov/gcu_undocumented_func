//! JR510 modem services share one QRTR router and one ordered GLINK reply queue (100005-MOB-0045).
use crate::qcom_ipc::{qrtr::{self, Router, RxEvent, LOCAL_NODE_AP}, rmtfs, servloc, tftp};
use crate::replies::Replies;

const STORAGE_PORT: u32 = 14;
const RESPONSE: usize = 25;

pub trait ModemStorage {
    fn respond(&mut self, node: u32, port: u32, input: &[u8], out: &mut [u8]) -> Option<usize>;
}

impl<W: rmtfs::Window> ModemStorage for rmtfs::Storage<'_, W> {
    fn respond(&mut self, node: u32, port: u32, input: &[u8], out: &mut [u8]) -> Option<usize> {
        self.handle(node, port, input, out).ok()
    }
}

// The panel trial permits one outstanding RAM reply and counts only local submissions.
pub struct PanelIo {
    limit: u8,
    sent: u8,
    pending: Option<bool>,
    writes: u8,
}

impl PanelIo {
    pub const fn new(limit: u8) -> Self {
        Self { limit, sent: 0, pending: None, writes: 0 }
    }

    pub fn pending(&self) -> bool { self.pending.is_some() }

    pub fn submitted(&mut self) {
        if let Some(write) = self.pending.take() {
            self.writes |= (write as u8) << self.sent;
            self.sent += 1;
        }
    }

    pub fn result(&self) -> Option<u8> {
        (self.limit != 0 && self.sent == self.limit).then_some(self.writes)
    }
}

pub struct Services<'a> {
    pub router: Router,
    storage: Option<&'a mut dyn ModemStorage>,
    open_replied: bool,
}

#[derive(Debug, Eq, PartialEq)]
pub enum FirstRequest { Locator, Tftp, Storage }

#[derive(Debug, Eq, PartialEq)]
pub enum NextRequest { Locator, Tftp, Open, Close, Io, Allocate, OtherStorage }

// Count locally submitted replies only on the private pre-WLFW profile.
#[derive(Default)]
pub struct DiscoveryTrace {
    counts: [u16; 9],
    transitions: [u8; 32],
    used: usize,
    clipped: bool,
}

impl DiscoveryTrace {
    const LABELS: &[u8; 9] = b"LOCIAFDRE";

    // The queue holds only local QMI responses and TFTP service output at this stop.
    fn class(packet: &[u8]) -> Option<usize> {
        use crate::qcom_ipc::qmi;
        let (h, data) = qrtr::decode_packet(packet).ok()?;
        if h.pkt_type != qrtr::PKT_DATA || h.src_node != LOCAL_NODE_AP || h.dst_node != 0
            || h.confirm_rx != 0 || h.dst_port == 0 || h.dst_port >= qrtr::PORT_CTRL
            || packet.len() != qrtr::HEADER_SIZE + ((data.len() + 3) & !3) { return None; }
        if matches!(h.src_port, servloc::DEFAULT_PORT | STORAGE_PORT) {
            let (header, fields) = qmi::TlvReader::parse(data).ok()?;
            if header.msg_type != qmi::MsgType::Response || data.len() != qmi::HEADER_SIZE + header.len as usize {
                return None;
            }
            let mut results = fields.iter().filter(|(tag, _)| *tag == qmi::TLV_RESULT);
            let (_, result) = results.next()?;
            if result.len() != 4 || results.next().is_some() { return None; }
            if !fields.find_result()?.is_ok() { return Some(8); }
            return match (h.src_port, header.msg_id) {
                (servloc::DEFAULT_PORT, servloc::MSG_IND_REGISTER | servloc::MSG_GET_DOMAIN_LIST | servloc::MSG_PFR) => Some(0),
                (STORAGE_PORT, id @ 1..=4) => Some(id as usize),
                _ => None,
            };
        }
        let op = u16::from_be_bytes(data.get(..2)?.try_into().ok()?);
        let session = (0x4000..=0xfffe).contains(&h.src_port);
        match op {
            tftp::OP_OACK if session && data.len() >= 6 && data.last() == Some(&0) => Some(5),
            tftp::OP_DATA if session && (4..=4 + tftp::MAX_BLKSIZE).contains(&data.len()) => Some(6),
            tftp::OP_ACK if session && data.len() == 4 => Some(7),
            tftp::OP_ERROR if (session || h.src_port == tftp::DEFAULT_PORT)
                && data.len() >= 5 && data.last() == Some(&0) => Some(8),
            _ => None,
        }
    }

    pub fn submitted(&mut self, packet: &[u8]) {
        let Some(index) = Self::class(packet) else { self.clipped = true; return; };
        let count = &mut self.counts[index];
        if *count == u16::MAX { self.clipped = true; } else { *count += 1; }
        let label = Self::LABELS[index];
        if self.transitions[..self.used].last() == Some(&label) { return; }
        if self.used == self.transitions.len() { self.clipped = true; return; }
        self.transitions[self.used] = label;
        self.used += 1;
    }
}

impl core::fmt::Display for DiscoveryTrace {
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(out, "runs=")?;
        for &label in &self.transitions[..self.used] { write!(out, "{}", label as char)?; }
        for (&label, &count) in Self::LABELS.iter().zip(&self.counts) {
            write!(out, " {}{}", label as char, count)?;
        }
        write!(out, " partial={}", self.clipped)
    }
}

impl<'a> Services<'a> {
    pub fn new(storage: Option<&'a mut dyn ModemStorage>) -> Result<Self, qrtr::Error> {
        let mut router = Router::new(LOCAL_NODE_AP);
        router.register_server(servloc::SERVICE_ID, servloc::INSTANCE_WORD, servloc::DEFAULT_PORT)?;
        for instance in [0, tftp::INSTANCE_WORD, 3] {
            router.register_server(tftp::SERVICE_ID, instance, tftp::DEFAULT_PORT)?;
        }
        if storage.is_some() {
            router.register_server(rmtfs::SERVICE_ID, rmtfs::INSTANCE, STORAGE_PORT)?;
        }
        Ok(Self { router, storage, open_replied: false })
    }

    // Announce the local services but never pass a diagnostic data packet to a responder.
    pub fn first_request(&mut self, wire: &[u8]) -> Result<Option<FirstRequest>, ()> {
        self.classify(wire, self.storage.is_some())
    }

    fn classify(&mut self, wire: &[u8], storage_port: bool) -> Result<Option<FirstRequest>, ()> {
        let (hdr, body) = qrtr::decode_packet(wire).map_err(|_| ())?;
        let end = qrtr::HEADER_SIZE + body.len();
        if hdr.src_node != 0 || (wire.len() != end && wire.len() != ((end + 3) & !3)) { return Err(()); }
        if hdr.pkt_type == qrtr::PKT_DATA {
            if self.router.remote_node() != Some(0) || hdr.dst_node != LOCAL_NODE_AP || body.is_empty()
                || hdr.src_port == qrtr::PORT_CTRL { return Err(()); }
            return match hdr.dst_port {
                servloc::DEFAULT_PORT => Ok(Some(FirstRequest::Locator)),
                tftp::DEFAULT_PORT => Ok(Some(FirstRequest::Tftp)),
                STORAGE_PORT if storage_port => Ok(Some(FirstRequest::Storage)),
                _ => Err(()),
            };
        }
        if !matches!(hdr.dst_node, LOCAL_NODE_AP | qrtr::NODE_BCAST) || hdr.src_port != qrtr::PORT_CTRL
            || hdr.dst_port != qrtr::PORT_CTRL { return Err(()); }
        let event = self.router.on_rx(wire).map_err(|_| ())?;
        match event {
            RxEvent::Control(qrtr::CtrlMsg::Bye | qrtr::CtrlMsg::Exit) => Err(()),
            RxEvent::Control(_) => Ok(None),
            _ => Err(()),
        }
    }

    // Stop before on_rx can queue RESUME_TX or a file responder can see the request.
    pub fn before_tftp(&self, wire: &[u8]) -> Result<bool, ()> {
        let (h, body) = qrtr::decode_packet(wire).map_err(|_| ())?;
        if h.pkt_type != qrtr::PKT_DATA { return Ok(false); }
        let end = qrtr::HEADER_SIZE + body.len();
        if self.router.remote_node() != Some(0) || h.src_node != 0 || h.dst_node != LOCAL_NODE_AP
            || h.src_port == 0 || h.src_port >= qrtr::PORT_CTRL || h.confirm_rx > 1 || body.is_empty()
            || (wire.len() != end && wire.len() != ((end + 3) & !3)) { return Err(()); }
        if h.dst_port == servloc::DEFAULT_PORT || (h.dst_port == STORAGE_PORT && self.storage.is_some()) {
            return Ok(false);
        }
        if h.dst_port != tftp::DEFAULT_PORT || body.len() < 3 || body.last() != Some(&0) { return Err(()); }
        let op = u16::from_be_bytes([body[0], body[1]]);
        let mut fields = body[2..body.len()-1].split(|&b| b == 0);
        if !matches!(op, tftp::OP_RRQ | tftp::OP_WRQ) || fields.next().ok_or(())?.is_empty()
            || !fields.next().ok_or(())?.eq_ignore_ascii_case(b"octet") { return Err(()); }
        while let Some(name) = fields.next() {
            if name.is_empty() || fields.next().ok_or(())?.is_empty() { return Err(()); }
        }
        Ok(true)
    }

    // Reuse listener validation. Only locator traffic and RAM metadata may pass this stop.
    pub fn before_io(&self, wire: &[u8]) -> Result<bool, ()> {
        if self.before_tftp(wire)? { return Err(()); }
        let (h, _) = qrtr::decode_packet(wire).map_err(|_| ())?;
        if h.pkt_type != qrtr::PKT_DATA || h.dst_port != STORAGE_PORT { return Ok(false); }
        match Self::operation(wire)? {
            1 | 2 | 4 => Ok(false),
            3 => Ok(true),
            _ => Err(()),
        }
    }

    // Keep the responder only for verified intermediate replies. Drop it at the configured limit.
    pub fn panel_io(&mut self, trial: &mut PanelIo, wire: &[u8], tx_busy: bool, replies: &mut Replies) -> Result<bool, ()> {
        use crate::qcom_ipc::qmi;
        if !(1..=5).contains(&trial.limit) || trial.pending() || trial.sent >= trial.limit
            || tx_busy || replies.front().is_some() || !self.before_io(wire)? { return Err(()); }
        let (hdr, body) = qrtr::decode_packet(wire).map_err(|_| ())?;
        let (req, fields) = qmi::TlvReader::parse(body).map_err(|_| ())?;
        let write = match fields.find(2) {
            Some([0]) => false,
            Some([1]) => true,
            _ => return Err(()),
        };
        let mut out = [0; RESPONSE];
        let storage = self.storage.take().ok_or(())?;
        let n = storage.respond(hdr.src_node, hdr.src_port, body, &mut out).ok_or(())?;
        let data = out.get(..n).ok_or(())?;
        let (ack, result) = qmi::TlvReader::parse(data).map_err(|_| ())?;
        if ack.msg_type != qmi::MsgType::Response || ack.msg_id != req.msg_id || ack.txn_id != req.txn_id
            || n != qmi::HEADER_SIZE + ack.len as usize || n != 14
            || result.find_result() != Some(qmi::QmiResult::SUCCESS) {
            return Err(());
        }
        self.router.on_rx(wire).map_err(|_| ())?;
        replies.push(STORAGE_PORT, hdr.src_node, hdr.src_port, data).map_err(|_| ())?;
        trial.pending = Some(write);
        if trial.sent + 1 < trial.limit { self.storage = Some(storage); }
        Ok(write)
    }

    // Observe one further destination without serving or acknowledging another data packet.
    pub fn after_locator(&mut self, wire: &[u8], tx_busy: bool) -> Result<Option<FirstRequest>, ()> {
        self.next_packet(wire, tx_busy, self.storage.is_some())
    }

    fn next_packet(&mut self, wire: &[u8], tx_busy: bool, storage_port: bool) -> Result<Option<FirstRequest>, ()> {
        let (hdr, _) = qrtr::decode_packet(wire).map_err(|_| ())?;
        if hdr.pkt_type == qrtr::PKT_HELLO || (hdr.pkt_type == qrtr::PKT_DATA &&
            (tx_busy || hdr.src_port == 0 || hdr.src_port >= qrtr::PORT_CTRL || hdr.confirm_rx > 1)) {
            return Err(());
        }
        self.classify(wire, storage_port)
    }

    // The storage capability has already been consumed. Record only the next request class.
    pub fn after_open(&mut self, wire: &[u8], tx_busy: bool, replies: &Replies) -> Result<Option<NextRequest>, ()> {
        if !self.open_replied || self.storage.is_some() || tx_busy || replies.front().is_some() { return Err(()); }
        let Some(port) = self.next_packet(wire, false, true)? else { return Ok(None); };
        self.open_replied = false;
        Ok(Some(match port {
            FirstRequest::Locator => NextRequest::Locator,
            FirstRequest::Tftp => NextRequest::Tftp,
            FirstRequest::Storage => match Self::operation(wire)? {
                1 => NextRequest::Open,
                2 => NextRequest::Close,
                3 => NextRequest::Io,
                4 => NextRequest::Allocate,
                _ => NextRequest::OtherStorage,
            }
        }))
    }

    // Inspect only the storage request envelope. The probe must never call respond or queue RESUME_TX.
    pub fn storage_envelope(&mut self, wire: &[u8], tx_busy: bool) -> Result<Option<u16>, ()> {
        match self.after_locator(wire, tx_busy)? {
            None => return Ok(None),
            Some(FirstRequest::Storage) => {}
            _ => return Err(()),
        }
        Self::operation(wire).map(Some)
    }

    fn operation(wire: &[u8]) -> Result<u16, ()> {
        use crate::qcom_ipc::qmi;
        let (_, body) = qrtr::decode_packet(wire).map_err(|_| ())?;
        let (header, _) = qmi::TlvReader::parse(body).map_err(|_| ())?;
        if header.msg_type != qmi::MsgType::Request || qmi::HEADER_SIZE + header.len as usize != body.len() {
            return Err(());
        }
        Ok(header.msg_id)
    }

    // Consume the RAM service once, before any allocation or data operation.
    pub fn one_storage_open(&mut self, wire: &[u8], tx_busy: bool, replies: &mut Replies) -> Result<bool, ()> {
        use crate::qcom_ipc::qmi;
        match self.storage_envelope(wire, tx_busy)? {
            None => return Ok(false),
            Some(1) if replies.front().is_none() => {}
            _ => return Err(()),
        }
        let (hdr, body) = qrtr::decode_packet(wire).map_err(|_| ())?;
        let (req, fields) = qmi::TlvReader::parse(body).map_err(|_| ())?;
        let mut args = fields.iter();
        let caller = match args.next() {
            Some((1, b"/boot/modem_fs1")) => 1,
            Some((1, b"/boot/modem_fs2")) => 2,
            _ => return Err(()),
        };
        if args.next().is_some() { return Err(()); }
        let mut out = [0; RESPONSE];
        let n = self.storage.take().ok_or(())?.respond(hdr.src_node, hdr.src_port, body, &mut out).ok_or(())?;
        let data = out.get(..n).ok_or(())?;
        let (ack, result) = qmi::TlvReader::parse(data).map_err(|_| ())?;
        if ack.msg_type != qmi::MsgType::Response || ack.msg_id != req.msg_id || ack.txn_id != req.txn_id
            || n != qmi::HEADER_SIZE + ack.len as usize || n != 21
            || result.find_result() != Some(qmi::QmiResult::SUCCESS) || result.find_u32(16) != Some(caller) {
            return Err(());
        }
        self.router.on_rx(wire).map_err(|_| ())?;
        replies.push(STORAGE_PORT, hdr.src_node, hdr.src_port, data).map_err(|_| ())?;
        self.open_replied = true;
        Ok(true)
    }

    // Admit one locator response on the private display probe.
    pub fn one_locator(&mut self, wire: &[u8], replies: &mut Replies, out: &mut [u8]) -> Result<bool, ()> {
        use crate::qcom_ipc::qmi;
        if self.first_request(wire)? != Some(FirstRequest::Locator) || replies.front().is_some() { return Err(()); }
        let (hdr, body) = qrtr::decode_packet(wire).map_err(|_| ())?;
        if hdr.src_port == 0 || hdr.src_port >= qrtr::PORT_CTRL || hdr.confirm_rx > 1 { return Err(()); }
        let (request, _) = qmi::TlvReader::parse(body).map_err(|_| ())?;
        if request.msg_type != qmi::MsgType::Request || qmi::HEADER_SIZE + request.len as usize != body.len()
            || !matches!(request.msg_id, servloc::MSG_GET_DOMAIN_LIST | servloc::MSG_IND_REGISTER | servloc::MSG_PFR) {
            return Err(());
        }
        let size = servloc::ServLoc::jr510().handle(body, out).map_err(|_| ())?;
        self.router.on_rx(wire).map_err(|_| ())?;
        replies.push(hdr.dst_port, hdr.src_node, hdr.src_port, &out[..size]).map_err(|_| ())?;
        Ok(hdr.confirm_rx != 0)
    }

    /// Consume storage requests here and leave the other application endpoints to their own state machines.
    pub fn receive<'b>(&mut self, wire: &'b [u8], replies: &mut Replies) -> Result<Option<RxEvent<'b>>, qrtr::Error> {
        // Validate the dedicated MPSS edge before HELLO or BYE can change the session.
        let Ok((hdr, body)) = qrtr::decode_packet(wire) else { return Ok(None); };
        let broadcast = hdr.pkt_type != qrtr::PKT_DATA && hdr.dst_node == qrtr::NODE_BCAST;
        if hdr.src_node != 0 || (hdr.dst_node != LOCAL_NODE_AP && !broadcast) { return Ok(None); }
        let end = qrtr::HEADER_SIZE + body.len();
        if wire.len() != end && wire.len() != ((end + 3) & !3) { return Ok(None); }
        let Ok(event) = self.router.on_rx(wire) else { return Ok(None); };
        if self.storage.is_some() && matches!(event, RxEvent::Control(qrtr::CtrlMsg::Bye | qrtr::CtrlMsg::Exit)) {
            self.storage = None;
            return Err(qrtr::Error::PeerClosed);
        }
        let RxEvent::Data { src_node, src_port, dst_port, payload, .. } = event else { return Ok(None); };
        if dst_port != STORAGE_PORT { return Ok(Some(event)); }
        let Some(storage) = self.storage.as_deref_mut() else { return Ok(None); };
        if self.router.remote_node() != Some(src_node) { return Ok(None); }
        // A full reply queue must never turn into an unacknowledged change to a modem volume.
        if replies.full() { return Err(qrtr::Error::TableFull); }
        let mut out = [0; RESPONSE];
        if let Some(n) = storage.respond(src_node, src_port, payload, &mut out) {
            let response = out.get(..n).ok_or(qrtr::Error::BufferTooSmall)?;
            replies.push(STORAGE_PORT, src_node, src_port, response)?;
        }
        Ok(None)
    }
}
