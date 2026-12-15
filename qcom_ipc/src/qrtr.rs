//! Qualcomm QRTR v1 framing, control protocol and AP-side Name Service (100005-MOB-0045, shared with 100005-MOB-0047).
//! Follows public QRTR v1 wire format (Linaro `linux-msm/qrtr` BSD-3-Clause & Linux `net/qrtr`, layouts only):
//! 32-byte header + 4-byte-padded payload; control port `0xFFFFFFFE`; instance word `(instance << 8) | version`.
#![allow(dead_code)]

use crate::shm::align4;

pub const VERSION_1: u32 = 1;
pub const HEADER_SIZE: usize = 32;
pub const CTRL_SIZE: usize = 20;

pub const PORT_CTRL: u32 = 0xFFFF_FFFE;
pub const NODE_BCAST: u32 = 0xFFFF_FFFF;
pub const LOCAL_NODE_AP: u32 = 1;

pub const PKT_DATA: u32 = 1;
pub const PKT_HELLO: u32 = 2;
pub const PKT_BYE: u32 = 3;
pub const PKT_NEW_SERVER: u32 = 4;
pub const PKT_DEL_SERVER: u32 = 5;
pub const PKT_DEL_CLIENT: u32 = 6;
pub const PKT_RESUME_TX: u32 = 7;
pub const PKT_EXIT: u32 = 8;
pub const PKT_PING: u32 = 9;
pub const PKT_NEW_LOOKUP: u32 = 10;
pub const PKT_DEL_LOOKUP: u32 = 11;

pub const MAX_LOCAL_SERVERS: usize = 16;
pub const MAX_REMOTE_SERVERS: usize = 64;
pub const MAX_LOOKUPS: usize = 32;
pub const MAX_CTRL_QUEUE: usize = 48;

/// Encodes `(version, instance)` into QRTR's `instance` word as libqrtr publishes it.
pub const fn encode_instance(version: u8, instance: u32) -> u32 {
    (instance << 8) | (version as u32)
}

/// QRTR v1 32-byte wire header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub version: u32,
    pub pkt_type: u32,
    pub src_node: u32,
    pub src_port: u32,
    pub confirm_rx: u32,
    pub size: u32,
    pub dst_node: u32,
    pub dst_port: u32,
}

/// One published QRTR service endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServiceEntry {
    pub service: u32,
    /// Packed `(instance_id << 8) | version`.
    pub instance: u32,
    pub node: u32,
    pub port: u32,
}

impl ServiceEntry {
    pub const fn version(self) -> u8 { (self.instance & 0xFF) as u8 }
    pub const fn instance_id(self) -> u32 { self.instance >> 8 }
}

/// Decoded QRTR control packet payload (20 bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CtrlMsg {
    Hello,
    Bye,
    Exit,
    Ping,
    NewServer(ServiceEntry),
    DelServer(ServiceEntry),
    DelClient { node: u32, port: u32 },
    ResumeTx { node: u32, port: u32 },
    NewLookup { service: u32, instance: u32, node: u32, port: u32 },
    DelLookup { service: u32, instance: u32, node: u32, port: u32 },
}

impl CtrlMsg {
    pub fn pkt_type(&self) -> u32 {
        match *self {
            Self::Hello => PKT_HELLO,
            Self::Bye => PKT_BYE,
            Self::Exit => PKT_EXIT,
            Self::Ping => PKT_PING,
            Self::NewServer(_) => PKT_NEW_SERVER,
            Self::DelServer(_) => PKT_DEL_SERVER,
            Self::DelClient { .. } => PKT_DEL_CLIENT,
            Self::ResumeTx { .. } => PKT_RESUME_TX,
            Self::NewLookup { .. } => PKT_NEW_LOOKUP,
            Self::DelLookup { .. } => PKT_DEL_LOOKUP,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    BufferTooSmall,
    Truncated,
    BadVersion(u32),
    BadCtrlType(u32),
    PeerClosed,
    TableFull,
}

/// Encodes a QRTR v1 packet (32-byte header + payload padded to 4 bytes) into `out`.
pub fn encode_packet(hdr: &Header, payload: &[u8], out: &mut [u8]) -> Result<usize, Error> {
    let padded = align4(payload.len());
    let total = HEADER_SIZE.checked_add(padded).ok_or(Error::BufferTooSmall)?;
    if out.len() < total { return Err(Error::BufferTooSmall); }
    out[0..4].copy_from_slice(&hdr.version.to_le_bytes());
    out[4..8].copy_from_slice(&hdr.pkt_type.to_le_bytes());
    out[8..12].copy_from_slice(&hdr.src_node.to_le_bytes());
    out[12..16].copy_from_slice(&hdr.src_port.to_le_bytes());
    out[16..20].copy_from_slice(&hdr.confirm_rx.to_le_bytes());
    out[20..24].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    out[24..28].copy_from_slice(&hdr.dst_node.to_le_bytes());
    out[28..32].copy_from_slice(&hdr.dst_port.to_le_bytes());
    out[HEADER_SIZE..HEADER_SIZE + payload.len()].copy_from_slice(payload);
    for b in &mut out[HEADER_SIZE + payload.len()..total] { *b = 0; }
    Ok(total)
}

/// Decodes a QRTR v1 wire packet into `(Header, payload)`.
pub fn decode_packet(wire: &[u8]) -> Result<(Header, &[u8]), Error> {
    if wire.len() < HEADER_SIZE { return Err(Error::Truncated); }
    let w = |i: usize| u32::from_le_bytes([wire[i], wire[i + 1], wire[i + 2], wire[i + 3]]);
    let version = w(0);
    if version != VERSION_1 { return Err(Error::BadVersion(version)); }
    let size = w(20) as usize;
    let end = HEADER_SIZE.checked_add(size).ok_or(Error::Truncated)?;
    if end > wire.len() { return Err(Error::Truncated); }
    let hdr = Header {
        version,
        pkt_type: w(4),
        src_node: w(8),
        src_port: w(12),
        confirm_rx: w(16),
        size: size as u32,
        dst_node: w(24),
        dst_port: w(28),
    };
    Ok((hdr, &wire[HEADER_SIZE..end]))
}

/// Encodes a 20-byte QRTR control message inside a QRTR v1 wire packet addressed to `PORT_CTRL`.
pub fn encode_ctrl(msg: &CtrlMsg, src_node: u32, dst_node: u32, out: &mut [u8]) -> Result<usize, Error> {
    let mut body = [0u8; CTRL_SIZE];
    let cmd = msg.pkt_type();
    body[0..4].copy_from_slice(&cmd.to_le_bytes());
    match *msg {
        CtrlMsg::Hello | CtrlMsg::Bye | CtrlMsg::Exit | CtrlMsg::Ping => {}
        CtrlMsg::NewServer(s) | CtrlMsg::DelServer(s) => {
            body[4..8].copy_from_slice(&s.service.to_le_bytes());
            body[8..12].copy_from_slice(&s.instance.to_le_bytes());
            body[12..16].copy_from_slice(&s.node.to_le_bytes());
            body[16..20].copy_from_slice(&s.port.to_le_bytes());
        }
        CtrlMsg::NewLookup { service, instance, node, port }
        | CtrlMsg::DelLookup { service, instance, node, port } => {
            body[4..8].copy_from_slice(&service.to_le_bytes());
            body[8..12].copy_from_slice(&instance.to_le_bytes());
            body[12..16].copy_from_slice(&node.to_le_bytes());
            body[16..20].copy_from_slice(&port.to_le_bytes());
        }
        CtrlMsg::DelClient { node, port } | CtrlMsg::ResumeTx { node, port } => {
            body[4..8].copy_from_slice(&node.to_le_bytes());
            body[8..12].copy_from_slice(&port.to_le_bytes());
        }
    }
    let hdr = Header {
        version: VERSION_1,
        pkt_type: cmd,
        src_node,
        src_port: PORT_CTRL,
        confirm_rx: 0,
        size: CTRL_SIZE as u32,
        dst_node,
        dst_port: PORT_CTRL,
    };
    encode_packet(&hdr, &body, out)
}

/// Decodes a 20-byte QRTR control payload.
pub fn decode_ctrl(pkt_type: u32, payload: &[u8]) -> Result<CtrlMsg, Error> {
    if payload.len() < CTRL_SIZE { return Err(Error::Truncated); }
    let w = |i: usize| u32::from_le_bytes([payload[i], payload[i + 1], payload[i + 2], payload[i + 3]]);
    let cmd = w(0);
    let kind = if cmd != 0 { cmd } else { pkt_type };
    match kind {
        PKT_HELLO => Ok(CtrlMsg::Hello),
        PKT_BYE => Ok(CtrlMsg::Bye),
        PKT_EXIT => Ok(CtrlMsg::Exit),
        PKT_PING => Ok(CtrlMsg::Ping),
        PKT_NEW_SERVER => Ok(CtrlMsg::NewServer(ServiceEntry {
            service: w(4),
            instance: w(8),
            node: w(12),
            port: w(16),
        })),
        PKT_DEL_SERVER => Ok(CtrlMsg::DelServer(ServiceEntry {
            service: w(4),
            instance: w(8),
            node: w(12),
            port: w(16),
        })),
        PKT_DEL_CLIENT => Ok(CtrlMsg::DelClient { node: w(4), port: w(8) }),
        PKT_RESUME_TX => Ok(CtrlMsg::ResumeTx { node: w(4), port: w(8) }),
        PKT_NEW_LOOKUP => Ok(CtrlMsg::NewLookup { service: w(4), instance: w(8), node: w(12), port: w(16) }),
        PKT_DEL_LOOKUP => Ok(CtrlMsg::DelLookup { service: w(4), instance: w(8), node: w(12), port: w(16) }),
        other => Err(Error::BadCtrlType(other)),
    }
}

/// Event returned by `Router::on_rx` for an incoming QRTR frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RxEvent<'a> {
    Data {
        src_node: u32,
        src_port: u32,
        dst_node: u32,
        dst_port: u32,
        payload: &'a [u8],
    },
    Control(CtrlMsg),
}

#[derive(Clone, Copy)]
struct Lookup {
    service: u32,
    instance: u32,
    node: u32,
    port: u32,
}

#[derive(Clone, Copy)]
struct QueuedCtrl {
    dst_node: u32,
    msg: CtrlMsg,
}

/// AP-side QRTR router and Name Service managing local servers, remote service discovery,
/// ephemeral client/transfer ports, and confirm-RX / RESUME_TX flow control.
pub struct Router {
    local_node: u32,
    remote_node: Option<u32>,
    hello_sent: bool,
    next_ephemeral: u32,
    local_servers: [Option<ServiceEntry>; MAX_LOCAL_SERVERS],
    remote_servers: [Option<ServiceEntry>; MAX_REMOTE_SERVERS],
    lookups: [Option<Lookup>; MAX_LOOKUPS],
    ctrl_q: [Option<QueuedCtrl>; MAX_CTRL_QUEUE],
    ctrl_head: usize,
    ctrl_tail: usize,
}

impl Router {
    pub const fn new(local_node: u32) -> Self {
        Self {
            local_node,
            remote_node: None,
            hello_sent: false,
            next_ephemeral: 0x4000,
            local_servers: [None; MAX_LOCAL_SERVERS],
            remote_servers: [None; MAX_REMOTE_SERVERS],
            lookups: [None; MAX_LOOKUPS],
            ctrl_q: [None; MAX_CTRL_QUEUE],
            ctrl_head: 0,
            ctrl_tail: 0,
        }
    }

    pub fn local_node(&self) -> u32 { self.local_node }
    pub fn remote_node(&self) -> Option<u32> { self.remote_node }

    /// Queues the initial broadcast `HELLO` once the GLINK `IPCRTR` channel opens.
    pub fn queue_hello(&mut self) {
        if !self.hello_sent {
            self.hello_sent = true;
            self.push_ctrl(NODE_BCAST, CtrlMsg::Hello);
        }
    }

    /// Allocates an ephemeral local port (`0x4000..=0xFFFE`) not colliding with registered local server ports.
    pub fn alloc_port(&mut self) -> u32 {
        for _ in 0..0xC000 {
            let p = self.next_ephemeral;
            self.next_ephemeral += 1;
            if self.next_ephemeral >= 0xFFFF { self.next_ephemeral = 0x4000; }
            if !self.local_servers.iter().flatten().any(|s| s.port == p) {
                return p;
            }
        }
        0x4000
    }

    /// Publishes a local server (e.g. Service Locator, TFTP, rmtfs) and announces it if the remote peer is up.
    pub fn register_server(&mut self, service: u32, instance: u32, port: u32) -> Result<ServiceEntry, Error> {
        let entry = ServiceEntry { service, instance, node: self.local_node, port };
        if let Some(existing) = self.local_servers.iter_mut().find(|s| {
            s.map_or(false, |e| e.service == service && e.instance == instance && e.port == port)
        }) {
            *existing = Some(entry);
            return Ok(entry);
        }
        let slot = self.local_servers.iter_mut().find(|s| s.is_none()).ok_or(Error::TableFull)?;
        *slot = Some(entry);
        if let Some(rnode) = self.remote_node {
            self.push_ctrl(rnode, CtrlMsg::NewServer(entry));
        }
        Ok(entry)
    }

    /// Looks up a remote service by `(service, optional version, optional instance_id)`.
    pub fn lookup(&self, service: u32, version: Option<u8>, instance_id: Option<u32>) -> Option<ServiceEntry> {
        self.remote_servers.iter().flatten().copied().find(|s| {
            s.service == service
                && version.map_or(true, |v| s.version() == v)
                && instance_id.map_or(true, |i| s.instance_id() == i)
        })
    }

    /// Convenience lookup returning the first remote server matching `service`.
    pub fn find_service(&self, service: u32) -> Option<ServiceEntry> { self.lookup(service, None, None) }

    /// Iterates all currently known remote servers.
    pub fn remote_servers(&self) -> impl Iterator<Item = ServiceEntry> + '_ {
        self.remote_servers.iter().flatten().copied()
    }

    /// Encodes a DATA packet from `(local_node, src_port)` to `(dst_node, dst_port)`.
    pub fn encode_data(
        &self,
        src_port: u32,
        dst_node: u32,
        dst_port: u32,
        confirm_rx: bool,
        payload: &[u8],
        out: &mut [u8],
    ) -> Result<usize, Error> {
        let hdr = Header {
            version: VERSION_1,
            pkt_type: PKT_DATA,
            src_node: self.local_node,
            src_port,
            confirm_rx: if confirm_rx { 1 } else { 0 },
            size: payload.len() as u32,
            dst_node,
            dst_port,
        };
        encode_packet(&hdr, payload, out)
    }

    /// Pops and encodes the next queued control packet (`HELLO`, `NEW_SERVER`, `RESUME_TX`, ...) into `out`.
    pub fn next_ctrl(&mut self, out: &mut [u8]) -> Option<Result<usize, Error>> {
        if self.ctrl_head == self.ctrl_tail { return None; }
        let item = self.ctrl_q[self.ctrl_head].take()?;
        self.ctrl_head = (self.ctrl_head + 1) % MAX_CTRL_QUEUE;
        Some(encode_ctrl(&item.msg, self.local_node, item.dst_node, out))
    }

    /// Processes an incoming QRTR wire packet from GLINK `IPCRTR`.
    /// Handles `confirm_rx` -> `RESUME_TX` and Name Service control messages automatically.
    pub fn on_rx<'a>(&mut self, wire: &'a [u8]) -> Result<RxEvent<'a>, Error> {
        let (hdr, payload) = decode_packet(wire)?;
        if hdr.confirm_rx != 0 {
            // RESUME_TX identifies the local destination (node, port) whose RX queue drained, sent back to src_node.
            self.push_ctrl(hdr.src_node, CtrlMsg::ResumeTx { node: hdr.dst_node, port: hdr.dst_port });
        }
        if hdr.pkt_type == PKT_DATA {
            return Ok(RxEvent::Data {
                src_node: hdr.src_node,
                src_port: hdr.src_port,
                dst_node: hdr.dst_node,
                dst_port: hdr.dst_port,
                payload,
            });
        }

        let ctrl = decode_ctrl(hdr.pkt_type, payload)?;
        match ctrl {
            CtrlMsg::Hello => {
                let peer = hdr.src_node;
                self.remote_node = Some(peer);
                if !self.hello_sent {
                    self.hello_sent = true;
                    self.push_ctrl(peer, CtrlMsg::Hello);
                }
                // Announce all local servers to the peer upon HELLO.
                let mut snap = [None; MAX_LOCAL_SERVERS];
                snap.copy_from_slice(&self.local_servers);
                for srv in snap.into_iter().flatten() {
                    self.push_ctrl(peer, CtrlMsg::NewServer(srv));
                }
            }
            CtrlMsg::Bye => {
                let peer = hdr.src_node;
                for s in &mut self.remote_servers {
                    if s.map_or(false, |e| e.node == peer) { *s = None; }
                }
                for l in &mut self.lookups {
                    if l.map_or(false, |e| e.node == peer) { *l = None; }
                }
                if self.remote_node == Some(peer) { self.remote_node = None; }
            }
            CtrlMsg::NewServer(entry) => {
                if !self.remote_servers.iter().flatten().any(|e| {
                    e.service == entry.service && e.instance == entry.instance && e.node == entry.node && e.port == entry.port
                }) {
                    if let Some(slot) = self.remote_servers.iter_mut().find(|s| s.is_none()) {
                        *slot = Some(entry);
                    }
                }
            }
            CtrlMsg::DelServer(entry) => {
                for s in &mut self.remote_servers {
                    if s.map_or(false, |e| {
                        e.service == entry.service && e.node == entry.node && e.port == entry.port
                    }) {
                        *s = None;
                    }
                }
            }
            CtrlMsg::NewLookup { service, instance, node, port } => {
                let lk = Lookup { service, instance, node, port };
                if let Some(slot) = self.lookups.iter_mut().find(|l| l.is_none()) {
                    *slot = Some(lk);
                }
                let mut snap = [None; MAX_LOCAL_SERVERS];
                snap.copy_from_slice(&self.local_servers);
                for srv in snap.into_iter().flatten() {
                    let svc_ok = service == 0 || srv.service == service;
                    let inst_ok = instance == 0 || srv.instance == instance;
                    if svc_ok && inst_ok {
                        self.push_ctrl(hdr.src_node, CtrlMsg::NewServer(srv));
                    }
                }
            }
            CtrlMsg::DelLookup { service, instance, node, port } => {
                for l in &mut self.lookups {
                    if l.map_or(false, |e| {
                        e.service == service && e.instance == instance && e.node == node && e.port == port
                    }) {
                        *l = None;
                    }
                }
            }
            CtrlMsg::DelClient { .. } | CtrlMsg::ResumeTx { .. } | CtrlMsg::Exit | CtrlMsg::Ping => {}
        }
        Ok(RxEvent::Control(ctrl))
    }

    fn push_ctrl(&mut self, dst_node: u32, msg: CtrlMsg) {
        let next_tail = (self.ctrl_tail + 1) % MAX_CTRL_QUEUE;
        if next_tail == self.ctrl_head { return; }
        self.ctrl_q[self.ctrl_tail] = Some(QueuedCtrl { dst_node, msg });
        self.ctrl_tail = next_tail;
    }
}
