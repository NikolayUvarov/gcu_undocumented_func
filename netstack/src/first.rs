//! The echo request of a neighbour the stack does not know yet (550-NET-0154). smoltcp answers such a request or loses it:
//! where the next hop's hardware address is unknown, an ARP request goes out in the answer's place. So the request is kept
//! here and given to smoltcp once more when the hop has told its address. One a card, KEPT_MS at most. No kernel here: host
//! tests (tests/network_budget/first_ping.rs).
use alloc::vec::Vec;

/// How long a request waits for its hop: as long as smoltcp waits before it asks for an address again.
pub const KEPT_MS: u64 = 1000;

type Address = [u8; 4];

#[derive(Clone, Copy, Default)]
enum Last {
    #[default]
    Other,
    Echo(usize),
    Arp { from: Address, to: Address },
}

struct Kept { frame: Vec<u8>, hop: Address, own: Address, since: u64 }

#[derive(Default)]
pub struct First { last: Last, asked: Option<(Address, Address)>, kept: Option<Kept> }

impl First {
    /// A frame the card gave, before smoltcp has it.
    pub fn came(&mut self, frame: &[u8]) {
        self.last = match arp(frame) {
            Some((_, from, to)) => Last::Arp { from, to },
            None if echo_request(frame) => Last::Echo(frame.len()),
            None => Last::Other,
        };
    }

    /// What smoltcp sent in answer to that frame.
    pub fn answered(&mut self, frame: &[u8]) {
        if let Some((1, own, hop)) = arp(frame) { self.asked = Some((hop, own)); }
    }

    /// Asked before the next frame is read into `frame`, which still holds the last one: a kept request whose hop has just
    /// told its address is put there, and its length is the answer. It is given once, whatever becomes of it.
    pub fn again(&mut self, frame: &mut [u8], now: u64) -> Option<usize> {
        let (last, asked) = (core::mem::take(&mut self.last), self.asked.take());
        if self.kept.as_ref().is_some_and(|kept| now.saturating_sub(kept.since) > KEPT_MS) { self.kept = None; }
        match (last, asked) {
            (Last::Echo(len), Some((hop, own))) => {
                let mut bytes = Vec::new();
                if bytes.try_reserve_exact(len).is_ok() {
                    bytes.extend_from_slice(frame.get(..len)?);
                    self.kept = Some(Kept { frame: bytes, hop, own, since: now });
                }
                None
            }
            (Last::Arp { from, to }, _) => {
                let kept = self.kept.take_if(|kept| kept.hop == from && kept.own == to)?;
                frame.get_mut(..kept.frame.len())?.copy_from_slice(&kept.frame);
                Some(kept.frame.len())
            }
            _ => None,
        }
    }
}

// An ARP message for IPv4 over Ethernet: its operation (1 a request), the sender's address and the one it is about.
fn arp(frame: &[u8]) -> Option<(u16, Address, Address)> {
    if frame.len() < 42 || frame[12..20] != [0x08, 0x06, 0, 1, 0x08, 0x00, 6, 4] { return None; }
    Some((u16::from_be_bytes([frame[20], frame[21]]), frame[28..32].try_into().ok()?, frame[38..42].try_into().ok()?))
}

// An ICMP echo request in one IPv4 packet, not a fragment.
fn echo_request(frame: &[u8]) -> bool {
    if frame.len() < 42 || frame[12..14] != [0x08, 0x00] || frame[14] >> 4 != 4 || frame[23] != 1 { return false; }
    if frame[20] & 0x3F != 0 || frame[21] != 0 { return false; }
    frame.get(14 + (frame[14] & 0x0F) as usize * 4) == Some(&8)
}
