//! The AIC8800D80's data frames over SDIO (205-DRV-0141), laid out as aic8800_fdrv moves them (rwnx_tx.c, rwnx_rx.c,
//! ipc_shared.h, hal_desc.h of orangepi-xunlong/linux-orangepi 3de7a14a, read for the layout only; no code taken).
//! A frame to send is a record of type 0x01: its header, the host descriptor (txdesc_api, 28 bytes: the payload's
//! length, a host id, the Ethernet addresses and type, queue, TID, interface, station, flags), then the Ethernet
//! frame's payload after its 14-byte header; the firmware makes the 802.11 frame. A host id with bit 31 asks for a
//! transmit confirm (a record of type 0x12: the status word, then the id's index). A frame received is a data record:
//! the 60-byte RX header (hw_rxhdr, 56 bytes, and the SDIO padding), then the 802.11 MPDU as heard, its security
//! header kept when the firmware decrypted it; the host makes the Ethernet frame from its addresses and LLC/SNAP.
use crate::bus::{self, Bad};

/// The host descriptor's bytes.
pub const DESC: usize = 28;
pub const ETHERNET_HEADER: usize = 14;
pub const FRAME_MIN: usize = ETHERNET_HEADER;
pub const FRAME_MAX: usize = 1514;
/// The longest data record sent: header, descriptor, payload.
pub const RECORD_MAX: usize = bus::RECORD_HEADER + DESC + FRAME_MAX - ETHERNET_HEADER;
/// A host id's bit asking for a transmit confirm (Linux sets it for EAPOL and some management frames).
pub const NEED_CONFIRM: u32 = 1 << 31;
/// The firmware's transmit queues (the descriptor's `ac`): best effort, voice.
pub const HWQ_BE: u8 = 1;
pub const HWQ_VO: u8 = 3;
/// A transmit confirm's status bits (union rwnx_hw_txstatus).
pub const TX_DONE: u32 = 1 << 0;
pub const ACKNOWLEDGED: u32 = 1 << 3;
/// hw_rxhdr's words: the status word of its RX vector (decryption in bits 2..4) and its flags word. The A733 board's
/// records put the PHY channel word (band 1, 5220 MHz on channel 44) at 40, so hw_vect is 40 bytes and phy_info 8: the
/// status at 36, the flags at 48 (205-KRN-0400's trial of 2026-12-19; 40 and 52 had been read from the header file).
pub const RX_STATUS_AT: usize = 36;
pub const RX_FLAGS_AT: usize = 48;
pub const RX_FLAG_80211_MPDU: u32 = 1 << 1;
pub const RX_FLAG_ORDER: u32 = 1 << 5;
pub const RX_FLAG_UPLOAD: u32 = 1 << 6;
/// How a frame came over the air (hw_rxhdr's vector, bytes 12 to 27): the PHY's format, its width (0: 20 MHz, 1: 40, 2: 80, 3: 160), its MCS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate { pub format: &'static str, pub width: u8, pub mcs: u8 }
pub fn rate(record: &[u8]) -> Option<Rate> {
    let v = record.get(12..28)?;
    let (format, mcs) = match v[0] & 0xF { 0 | 1 => ("802.11A/B/G", v[4] >> 4), 2 | 3 => ("802.11N", v[7] & 0x7F), 4 => ("802.11AC", v[9] & 0xF), 5..=8 => ("802.11AX", v[12] & 0xF), _ => return None };
    Some(Rate { format, width: v[0] >> 4 & 7, mcs })
}
/// The decryption the RX vector reports (RWNX_RX_HD_DECR_*): the security header's length it leaves in the frame.
pub const DECR_NONE: u32 = 0;
pub const DECR_WEP: u32 = 1;
pub const DECR_TKIP: u32 = 2;
pub const DECR_CCMP128: u32 = 3;
/// The frame control's bit that more fragments follow; the fragment's number is the sequence control's low four bits.
const MORE_FRAGMENTS: u16 = 1 << 10;
const LLC_SNAP: [u8; 6] = [0xAA, 0xAA, 0x03, 0x00, 0x00, 0x00];
const LLC_BRIDGE: [u8; 6] = [0xAA, 0xAA, 0x03, 0x00, 0x00, 0xF8];

/// The record for Ethernet `frame` (14 to 1514 bytes) to station `sta` of interface `vif`, at the start of `out`: its
/// bytes before the bus pads it.
pub fn encode(out: &mut [u8], frame: &[u8], vif: u8, sta: u8, tid: u8, queue: u8, hostid: u32) -> Result<usize, Bad> {
    if !(FRAME_MIN..=FRAME_MAX).contains(&frame.len()) { return Err(Bad::Field("frame length", frame.len() as u32)); }
    let payload = &frame[ETHERNET_HEADER..];
    let length = DESC + payload.len();
    if out.len() < bus::RECORD_HEADER + length { return Err(Bad::Field("record buffer", out.len() as u32)); }
    out[..bus::RECORD_HEADER].copy_from_slice(&bus::record_header(length, bus::TYPE_DATA));
    let d = &mut out[bus::RECORD_HEADER..bus::RECORD_HEADER + DESC];
    d.fill(0);
    d[0..2].copy_from_slice(&(payload.len() as u16).to_le_bytes());
    d[4..8].copy_from_slice(&hostid.to_le_bytes());
    d[8..14].copy_from_slice(&frame[0..6]);
    d[14..20].copy_from_slice(&frame[6..12]);
    // The type as on the wire: Linux copies the header's big-endian h_proto.
    d[20..22].copy_from_slice(&frame[12..14]);
    (d[22], d[23], d[24], d[25]) = (queue, tid, vif, sta);
    out[bus::RECORD_HEADER + DESC..bus::RECORD_HEADER + length].copy_from_slice(payload);
    Ok(bus::RECORD_HEADER + length)
}

/// A transmit confirm's body: the status word and the index the host id carried.
pub fn confirm(body: &[u8]) -> Result<(u32, u32), Bad> {
    if body.len() < 8 { return Err(Bad::Param(body.len(), 8)); }
    Ok((u32::from_le_bytes(body[0..4].try_into().unwrap()), u32::from_le_bytes(body[4..8].try_into().unwrap())))
}

/// A received data frame, as Ethernet: destination, source, the transmitter (the BSSID from an access point), the
/// type as on the wire, the payload; whether the firmware decrypted it; the RX header's interface and station.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Received<'a> { pub dst: [u8; 6], pub src: [u8; 6], pub transmitter: [u8; 6], pub ethertype: [u8; 2], pub payload: &'a [u8], pub protected: bool, pub vif: u8, pub sta: u8 }

impl Received<'_> {
    /// The Ethernet frame into `out`: its length.
    pub fn ethernet(&self, out: &mut [u8]) -> Option<usize> {
        let length = ETHERNET_HEADER + self.payload.len();
        if length > FRAME_MAX || out.len() < length { return None; }
        out[0..6].copy_from_slice(&self.dst);
        out[6..12].copy_from_slice(&self.src);
        out[12..14].copy_from_slice(&self.ethertype);
        out[ETHERNET_HEADER..length].copy_from_slice(self.payload);
        Some(length)
    }
}

/// The frames of a data record (the bus's `Record::Data`: RX header and MPDU) for the host, in order: one, or an
/// A-MSDU's (802.11-2020 9.3.2.2). None for what the host does not take: not uploaded, a management frame, a frame with
/// no data, a fragment, to the DS, a cipher it does not read. A record shorter than its MPDU is refused.
pub fn receive(record: &[u8]) -> Result<Frames<'_>, Bad> {
    if record.len() < bus::RX_HW_HEADER { return Err(Bad::Param(record.len(), bus::RX_HW_HEADER)); }
    let length = u16::from_le_bytes([record[0], record[1]]) as usize;
    if record.len() < bus::RX_HW_HEADER + length { return Err(Bad::Param(record.len(), bus::RX_HW_HEADER + length)); }
    let word = |at: usize| u32::from_le_bytes(record[at..at + 4].try_into().unwrap());
    let flags = word(RX_FLAGS_AT);
    let mpdu = &record[bus::RX_HW_HEADER..bus::RX_HW_HEADER + length];
    let nothing = Frames { aggregate: false, tid: None, number: 0, ordered: false, transmitter: [0; 6], dst: [0; 6], src: [0; 6], protected: false, vif: 0, sta: 0, rest: &[] };
    if flags & RX_FLAG_UPLOAD == 0 || flags & RX_FLAG_80211_MPDU != 0 || mpdu.len() < 24 { return Ok(nothing); }
    let control = u16::from_le_bytes([mpdu[0], mpdu[1]]);
    let (kind, subtype) = (control >> 2 & 3, control >> 4 & 0xF);
    // Data (type 2) with data in it (subtype bit 2 clear); QoS data has two more header bytes, an HT control four.
    if kind != 2 || subtype & 0x4 != 0 { return Ok(nothing); }
    // A fragment is no frame, and the chip leaves putting them together to the host (205-DRV-0197): none is taken.
    if control & MORE_FRAGMENTS != 0 || mpdu[22] & 0xF != 0 { return Ok(nothing); }
    let qos = subtype & 0x8 != 0;
    let mut header = 24 + if qos { 2 } else { 0 };
    if qos && control & 0x8000 != 0 { header += 4; }
    let address = |at: usize| -> [u8; 6] { mpdu[at..at + 6].try_into().unwrap() };
    let (dst, src) = match control >> 8 & 3 {
        0 => (address(4), address(10)),
        2 => (address(4), address(16)),
        _ => return Ok(nothing),
    };
    let security = match word(RX_STATUS_AT) >> 2 & 7 {
        DECR_NONE => 0,
        DECR_WEP => 4,
        DECR_TKIP | DECR_CCMP128 => 8,
        _ => return Ok(nothing),
    };
    let Some(rest) = mpdu.get(header + security..) else { return Ok(nothing) };
    let aggregate = qos && mpdu[24] & 0x80 != 0;
    // An ordinary frame whose A-MSDU bit was set on the way begins with LLC/SNAP where a first destination would be:
    // the bit is not covered by the cipher (802.11-2020 12.5.3.3.3), so such a one is not taken apart.
    if aggregate && rest.starts_with(&LLC_SNAP) { return Ok(nothing); }
    let number = u16::from_le_bytes([mpdu[22], mpdu[23]]) >> 4;
    Ok(Frames { aggregate, tid: qos.then(|| mpdu[24] & 0xF), number, ordered: flags & RX_FLAG_ORDER != 0, transmitter: address(10), dst, src, protected: security != 0, vif: (flags >> 8) as u8, sta: (flags >> 16) as u8, rest })
}

/// A data record's frames; those without an LLC/SNAP header are passed over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frames<'a> {
    pub aggregate: bool,
    /// QoS data's priority (TID); the MPDU's sequence number; whether the chip says that it belongs into a Block Ack session's order.
    pub tid: Option<u8>,
    pub number: u16,
    pub ordered: bool,
    pub transmitter: [u8; 6],
    dst: [u8; 6],
    src: [u8; 6],
    pub protected: bool,
    pub vif: u8,
    pub sta: u8,
    rest: &'a [u8],
}

impl Frames<'_> {
    /// Sent to a group of stations: no Block Ack session has such.
    pub fn group(&self) -> bool { self.dst[0] & 1 != 0 }
}

impl<'a> Iterator for Frames<'a> {
    type Item = Received<'a>;
    fn next(&mut self) -> Option<Received<'a>> {
        loop {
            let (dst, src, body) = if self.aggregate {
                let head = self.rest.get(..ETHERNET_HEADER)?;
                let length = u16::from_be_bytes([head[12], head[13]]) as usize;
                let Some(body) = self.rest.get(ETHERNET_HEADER..ETHERNET_HEADER + length).filter(|_| length > 0) else { self.rest = &[]; return None };
                // Every subframe but the last is padded to four bytes.
                self.rest = self.rest.get((ETHERNET_HEADER + length).next_multiple_of(4)..).unwrap_or(&[]);
                (head[..6].try_into().unwrap(), head[6..12].try_into().unwrap(), body)
            } else {
                if self.rest.is_empty() { return None; }
                (self.dst, self.src, core::mem::take(&mut self.rest))
            };
            if body.len() < 8 || (body[..6] != LLC_SNAP && body[..6] != LLC_BRIDGE) { continue; }
            return Some(Received { dst, src, transmitter: self.transmitter, ethertype: [body[6], body[7]], payload: &body[8..], protected: self.protected, vif: self.vif, sta: self.sta });
        }
    }
}
