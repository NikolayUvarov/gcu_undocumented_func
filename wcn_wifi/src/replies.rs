//! Bounded JR510 QRTR replies. Pop only when GLINK has taken a private copy.
use crate::qcom_ipc::qrtr::{self, Error, Header, LOCAL_NODE_AP, PKT_DATA, VERSION_1};

const CAPACITY: usize = 8;
const SIZE: usize = 8256;

pub struct Replies {
    packets: [[u8; SIZE]; CAPACITY],
    lengths: [usize; CAPACITY],
    head: usize,
    count: usize,
}

impl Replies {
    pub const EMPTY: Self = Self {
        packets: [[0; SIZE]; CAPACITY],
        lengths: [0; CAPACITY],
        head: 0,
        count: 0,
    };

    pub fn full(&self) -> bool { self.count == CAPACITY }

    pub fn push(&mut self, port: u32, node: u32, peer: u32, data: &[u8]) -> Result<(), Error> {
        if self.count == CAPACITY { return Err(Error::TableFull); }
        let tail = (self.head + self.count) % CAPACITY;
        let hdr = Header {
            version: VERSION_1, pkt_type: PKT_DATA, src_node: LOCAL_NODE_AP, src_port: port,
            dst_node: node, dst_port: peer, confirm_rx: 0, size: data.len() as u32,
        };
        self.lengths[tail] = qrtr::encode_packet(&hdr, data, &mut self.packets[tail])?;
        self.count += 1;
        Ok(())
    }

    pub fn front(&self) -> Option<&[u8]> {
        (self.count != 0).then(|| &self.packets[self.head][..self.lengths[self.head]])
    }

    pub fn sent(&mut self) {
        if self.count == 0 { return; }
        self.head = (self.head + 1) % CAPACITY;
        self.count -= 1;
    }
}
