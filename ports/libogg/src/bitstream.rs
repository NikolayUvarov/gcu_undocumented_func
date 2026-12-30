#![forbid(unsafe_code)]
//! Pure safe `#![no_std]` RFC 3533 Ogg page CRC-32 (`0x04C11DB7` direct MSB-first), packet lacing
//! muxer/demuxer, and LSB-first bitpacker core for `ports/libogg/` (`650-DEV-0013`).

use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;

const fn build_ogg_crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut r = (i as u32) << 24;
        let mut j = 0;
        while j < 8 {
            if (r & 0x8000_0000) != 0 {
                r = (r << 1) ^ 0x04C1_1DB7;
            } else {
                r <<= 1;
            }
            j += 1;
        }
        table[i] = r;
        i += 1;
    }
    table
}

const OGG_CRC_TABLE: [u32; 256] = build_ogg_crc_table();

pub fn ogg_crc32(mut crc: u32, data: &[u8]) -> u32 {
    for &b in data {
        let idx = (((crc >> 24) as u8) ^ b) as usize;
        crc = (crc << 8) ^ OGG_CRC_TABLE[idx];
    }
    crc
}

pub fn compute_page_crc(header: &[u8], body: &[u8]) -> u32 {
    if header.len() < 27 {
        return 0;
    }
    let mut crc = ogg_crc32(0, &header[..22]);
    crc = ogg_crc32(crc, &[0, 0, 0, 0]);
    crc = ogg_crc32(crc, &header[26..]);
    ogg_crc32(crc, body)
}

#[derive(Clone, Debug)]
pub struct DecodedPacket {
    pub data: Vec<u8>,
    pub b_o_s: bool,
    pub e_o_s: bool,
    pub granulepos: i64,
    pub packetno: i64,
}

#[derive(Clone, Debug)]
struct PendingSegment {
    bytes: Vec<u8>,
    completes_packet: bool,
    e_o_s: bool,
    granulepos: i64,
}

#[derive(Debug)]
pub struct StreamCore {
    pub serialno: i32,
    pub pageno: i64,
    pub b_o_s_emitted: bool,
    pub e_o_s_seen: bool,
    // Encoder queue
    tx_segments: VecDeque<PendingSegment>,
    tx_continued: bool,
    pub last_tx_header: Vec<u8>,
    pub last_tx_body: Vec<u8>,
    // Decoder state
    rx_partial: Vec<u8>,
    rx_need_continued: bool,
    rx_first_packet_done: bool,
    rx_packetno: i64,
    rx_packets: VecDeque<DecodedPacket>,
    pub current_rx_packet: Vec<u8>,
}

impl StreamCore {
    pub fn new(serialno: i32) -> Self {
        Self {
            serialno,
            pageno: 0,
            b_o_s_emitted: false,
            e_o_s_seen: false,
            tx_segments: VecDeque::new(),
            tx_continued: false,
            last_tx_header: Vec::new(),
            last_tx_body: Vec::new(),
            rx_partial: Vec::new(),
            rx_need_continued: false,
            rx_first_packet_done: false,
            rx_packetno: 0,
            rx_packets: VecDeque::new(),
            current_rx_packet: Vec::new(),
        }
    }

    pub fn reset(&mut self, new_serial: Option<i32>) {
        if let Some(sn) = new_serial {
            self.serialno = sn;
        }
        self.pageno = 0;
        self.b_o_s_emitted = false;
        self.e_o_s_seen = false;
        self.tx_segments.clear();
        self.tx_continued = false;
        self.rx_partial.clear();
        self.rx_need_continued = false;
        self.rx_first_packet_done = false;
        self.rx_packetno = 0;
        self.rx_packets.clear();
    }

    pub fn packetin(&mut self, data: &[u8], e_o_s: bool, granulepos: i64) {
        let mut offset = 0usize;
        loop {
            let rem = data.len() - offset;
            if rem >= 255 {
                self.tx_segments.push_back(PendingSegment {
                    bytes: data[offset..offset + 255].to_vec(),
                    completes_packet: false,
                    e_o_s: false,
                    granulepos: -1,
                });
                offset += 255;
            } else {
                self.tx_segments.push_back(PendingSegment {
                    bytes: data[offset..].to_vec(),
                    completes_packet: true,
                    e_o_s,
                    granulepos,
                });
                break;
            }
        }
        if e_o_s {
            self.e_o_s_seen = true;
        }
    }

    pub fn emit_page(&mut self, force_flush: bool) -> bool {
        if self.tx_segments.is_empty() {
            return false;
        }
        if !force_flush {
            let total_bytes: usize = self.tx_segments.iter().map(|s| s.bytes.len()).sum();
            let has_eos = self.tx_segments.iter().any(|s| s.e_o_s);
            if !self.b_o_s_emitted {
                // BOS packet always flushes its own page when complete
                if !self.tx_segments.iter().any(|s| s.completes_packet)
                    && self.tx_segments.len() < 255
                {
                    return false;
                }
            } else if total_bytes < 4096 && self.tx_segments.len() < 255 && !has_eos {
                return false;
            }
        }

        let max_segs = if !self.b_o_s_emitted {
            // Keep BOS header packet alone on page 0 per Vorbis/Ogg convention
            let mut n = 0usize;
            for seg in &self.tx_segments {
                n += 1;
                if seg.completes_packet || n == 255 {
                    break;
                }
            }
            n
        } else {
            self.tx_segments.len().min(255)
        };

        let mut lacing = Vec::with_capacity(max_segs);
        let mut body = Vec::new();
        let mut page_granule: i64 = -1;
        let mut page_eos = false;
        let continued = self.tx_continued;
        let mut last_completed = true;

        for _ in 0..max_segs {
            let seg = self.tx_segments.pop_front().unwrap();
            lacing.push(seg.bytes.len() as u8);
            body.extend_from_slice(&seg.bytes);
            if seg.completes_packet {
                page_granule = seg.granulepos;
                if seg.e_o_s {
                    page_eos = true;
                }
                last_completed = true;
            } else {
                last_completed = false;
            }
        }
        self.tx_continued = !last_completed;

        let mut header_type: u8 = 0;
        if continued {
            header_type |= 0x01;
        }
        if !self.b_o_s_emitted {
            header_type |= 0x02;
            self.b_o_s_emitted = true;
        }
        if page_eos {
            header_type |= 0x04;
        }

        let mut hdr = Vec::with_capacity(27 + lacing.len());
        hdr.extend_from_slice(b"OggS");
        hdr.push(0); // stream_structure_version = 0
        hdr.push(header_type);
        hdr.extend_from_slice(&page_granule.to_le_bytes());
        hdr.extend_from_slice(&self.serialno.to_le_bytes());
        hdr.extend_from_slice(&(self.pageno as u32).to_le_bytes());
        hdr.extend_from_slice(&[0, 0, 0, 0]); // CRC placeholder
        hdr.push(lacing.len() as u8);
        hdr.extend_from_slice(&lacing);

        let crc = compute_page_crc(&hdr, &body);
        hdr[22..26].copy_from_slice(&crc.to_le_bytes());

        self.pageno += 1;
        self.last_tx_header = hdr;
        self.last_tx_body = body;
        true
    }

    pub fn pagein(&mut self, header: &[u8], body: &[u8]) -> Result<(), ()> {
        if header.len() < 27 || &header[..4] != b"OggS" || header[4] != 0 {
            return Err(());
        }
        let seg_count = header[26] as usize;
        if header.len() < 27 + seg_count {
            return Err(());
        }
        let lacing = &header[27..27 + seg_count];
        let expected_body: usize = lacing.iter().map(|&x| x as usize).sum();
        if body.len() < expected_body {
            return Err(());
        }
        let page_serial = i32::from_le_bytes([header[14], header[15], header[16], header[17]]);
        if page_serial != self.serialno {
            return Err(());
        }
        let flags = header[5];
        let is_continued = (flags & 0x01) != 0;
        let is_bos = (flags & 0x02) != 0;
        let is_eos = (flags & 0x04) != 0;
        let page_granule = i64::from_le_bytes([
            header[6], header[7], header[8], header[9], header[10], header[11], header[12],
            header[13],
        ]);

        if !is_continued && !self.rx_partial.is_empty() {
            self.rx_partial.clear();
        }
        if is_continued && !self.rx_need_continued {
            // Drop orphan continuation segments until first packet boundary
            self.rx_partial.clear();
        }

        // Find last completed packet index on this page so it gets `page_granule` & `is_eos`.
        let last_complete_seg = lacing.iter().rposition(|&l| l < 255);
        let mut body_off = 0usize;
        let mut dropping_orphan = is_continued && !self.rx_need_continued;

        for (s_idx, &seg_len_u8) in lacing.iter().enumerate() {
            let seg_len = seg_len_u8 as usize;
            let chunk = &body[body_off..body_off + seg_len];
            body_off += seg_len;

            if dropping_orphan {
                if seg_len < 255 {
                    dropping_orphan = false;
                }
                continue;
            }

            self.rx_partial.extend_from_slice(chunk);
            if seg_len < 255 {
                let pkt_bos = is_bos && !self.rx_first_packet_done;
                self.rx_first_packet_done = true;
                let is_last_on_page = last_complete_seg == Some(s_idx);
                let pkt_granule = if is_last_on_page { page_granule } else { -1 };
                let pkt_eos = is_eos && is_last_on_page;
                let pkt_no = self.rx_packetno;
                self.rx_packetno += 1;
                if pkt_eos {
                    self.e_o_s_seen = true;
                }
                self.rx_packets.push_back(DecodedPacket {
                    data: core::mem::take(&mut self.rx_partial),
                    b_o_s: pkt_bos,
                    e_o_s: pkt_eos,
                    granulepos: pkt_granule,
                    packetno: pkt_no,
                });
                self.rx_need_continued = false;
            } else {
                self.rx_need_continued = true;
            }
        }
        Ok(())
    }

    pub fn packetout(&mut self, consume: bool) -> Option<DecodedPacket> {
        if consume {
            self.rx_packets.pop_front()
        } else {
            self.rx_packets.front().cloned()
        }
    }
}

/// Inspect buffer from `start` for a valid CRC-verified `"OggS"` page.
/// Returns:
/// - `Ok(Some((header_len, body_len)))` if a full valid page starts at `buf[0]`;
/// - `Ok(None)` if more bytes are needed;
/// - `Err(skip_bytes)` (`>= 1`) if `buf[0]` is not a valid page header or fails CRC.
pub fn probe_ogg_page(buf: &[u8]) -> Result<Option<(usize, usize)>, usize> {
    if buf.len() < 27 {
        if let Some(pos) = find_oggs_magic(&buf[1..]) {
            if !buf.starts_with(&b"OggS"[..buf.len().min(4)]) {
                return Err(1 + pos);
            }
        }
        return Ok(None);
    }
    if &buf[..4] != b"OggS" || buf[4] != 0 {
        let next = find_oggs_magic(&buf[1..]).map_or(buf.len(), |p| 1 + p);
        return Err(next);
    }
    let segs = buf[26] as usize;
    let hdr_len = 27 + segs;
    if buf.len() < hdr_len {
        return Ok(None);
    }
    let body_len: usize = buf[27..hdr_len].iter().map(|&x| x as usize).sum();
    if buf.len() < hdr_len + body_len {
        return Ok(None);
    }
    let stored_crc = u32::from_le_bytes([buf[22], buf[23], buf[24], buf[25]]);
    let calc_crc = compute_page_crc(&buf[..hdr_len], &buf[hdr_len..hdr_len + body_len]);
    if stored_crc != calc_crc {
        let next = find_oggs_magic(&buf[1..]).map_or(1, |p| 1 + p);
        return Err(next);
    }
    Ok(Some((hdr_len, body_len)))
}

fn find_oggs_magic(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"OggS")
}

// Pure safe LSB-first bit reader/writer helpers
pub fn bitpack_read_lsb(buf: &[u8], byte_pos: usize, bit_pos: usize, bits: usize) -> Option<u32> {
    if bits > 32 {
        return None;
    }
    if bits == 0 {
        return Some(0);
    }
    let total_bits = byte_pos.checked_mul(8)?.checked_add(bit_pos)?;
    let end_bits = total_bits.checked_add(bits)?;
    if end_bits > buf.len().saturating_mul(8) {
        return None;
    }
    let mut acc: u64 = 0;
    let needed_bytes = ((bit_pos + bits + 7) / 8).min(5);
    for k in 0..needed_bytes {
        acc |= (buf[byte_pos + k] as u64) << (k * 8);
    }
    let mask = if bits == 32 {
        u32::MAX as u64
    } else {
        (1u64 << bits) - 1
    };
    Some(((acc >> bit_pos) & mask) as u32)
}

pub fn bitpack_write_lsb(buf: &mut Vec<u8>, byte_pos: &mut usize, bit_pos: &mut usize, value: u32, bits: usize) {
    if bits == 0 || bits > 32 {
        return;
    }
    let need_len = *byte_pos + ((*bit_pos + bits + 7) / 8) + 4;
    if buf.len() < need_len {
        buf.resize(need_len.max(256), 0);
    }
    let mask = if bits == 32 {
        u32::MAX as u64
    } else {
        (1u64 << bits) - 1
    };
    let shifted = ((value as u64) & mask) << (*bit_pos);
    let touch = (*bit_pos + bits + 7) / 8;
    for k in 0..touch {
        buf[*byte_pos + k] |= ((shifted >> (k * 8)) & 0xFF) as u8;
    }
    let total = *bit_pos + bits;
    *byte_pos += total / 8;
    *bit_pos = total & 7;
}

#[allow(dead_code)]
pub fn new_zeroed_buf(n: usize) -> Vec<u8> {
    vec![0u8; n]
}
