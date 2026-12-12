//! A Novatek NT36xxx firmware file for host download, as Novatek's nt36xxx_fw_update.c (Xiaomi's frost kernel) reads
//! it: its length to write, ended by "NVT" or "MOD" in a 4 KiB sector's last bytes; its version and the version's
//! complement in the last sector's first two bytes; its partitions from the header: ILM and DLM (bin, SRAM, size; their
//! CRC at 0x18), the info sections at 0x30 (SRAM, size, bin, CRC; half the header's when a second header is cascaded),
//! and the DLM's overlay sections. Where the chip has no CRC in hardware, each partition's checksum is computed as the
//! driver does it. No `mind` here: tests/nvt_ts_host.rs.
#![allow(dead_code)]

pub const SECTOR: usize = 4096;
pub const PARTS_MAX: usize = 48;
const ILM_DLM: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Ilm, Dlm, Header, Info(u8), Overlay(u8) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part { pub kind: Kind, pub bin: u32, pub sram: u32, pub size: u32, pub crc: u32 }

impl Part {
    const NONE: Part = Part { kind: Kind::Ilm, bin: 0, sram: 0, size: 0, crc: 0 };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinError {
    /// No sector ends with "NVT" or "MOD".
    NoEndFlag,
    /// The version and its complement do not add up to 0xFF: (version, bar).
    Version(u8, u8),
    /// More partitions than PARTS_MAX: (count).
    TooMany(usize),
    /// A partition reaches past the file: (index, end).
    Range(usize, u64),
    /// Shorter than its header.
    Short,
}

pub struct Image<'a> {
    pub data: &'a [u8],
    /// The bytes up to the end flag's sector.
    pub write_size: usize,
    pub version: u8,
    /// A second header is cascaded: the controller copies the sections itself (TX auto copy).
    pub cascade: bool,
    pub parts: [Part; PARTS_MAX],
    pub count: usize,
}

fn word(data: &[u8], at: usize) -> Result<u32, BinError> {
    data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or(BinError::Short)
}

/// The checksum nt36xxx_fw_update.c computes for a chip without CRC in hardware: the bytes from `bin` through
/// `bin + size` (size + 1 of them) and the size, summed, negated.
pub fn checksum(data: &[u8], bin: usize, size: usize) -> u32 {
    let sum = data[bin..=bin + size].iter().fold(0u32, |s, &b| s.wrapping_add(b as u32)).wrapping_add(size as u32);
    (!sum).wrapping_add(1)
}

impl<'a> Image<'a> {
    pub fn parse(data: &'a [u8], hw_crc: u8) -> Result<Self, BinError> {
        let sectors = data.len() / SECTOR;
        let write_size = (1..=sectors).rev().map(|i| i * SECTOR)
            .find(|&end| matches!(&data[end - 3..end], b"NVT" | b"MOD")).ok_or(BinError::NoEndFlag)?;
        let (version, bar) = (data[write_size - SECTOR], data[write_size - SECTOR + 1]);
        if version as u16 + bar as u16 != 0xFF { return Err(BinError::Version(version, bar)); }
        if data.len() < 0x30 { return Err(BinError::Short); }
        let end = word(data, 0)? as usize;
        let cascade = data[0x20] & 0x02 != 0;
        // Info sections from 0x30, 16 bytes each, up to the header's end (half of it, and one more, when cascaded).
        let limit = if cascade { end / 2 } else { end };
        let mut info = if limit > 0x30 { (limit - 0x30).div_ceil(0x10) } else { 0 };
        if cascade { info += 1; }
        let overlays = if data[0x28] & 0x10 != 0 { (data[0x28] & 0x0F) as usize } else { 0 };
        let count = ILM_DLM + overlays + info;
        if count > PARTS_MAX { return Err(BinError::TooMany(count)); }
        let mut parts = [Part::NONE; PARTS_MAX];
        // As the driver keeps it: past the header, a section without a cascaded one is read where the last one was.
        let (mut header_found, mut pos) = (false, 0usize);
        for list in 0..count {
            let (kind, sram, size, bin, crc_at) = if list < ILM_DLM {
                let kind = if list == 0 { Kind::Ilm } else { Kind::Dlm };
                (kind, word(data, 4 + list * 12)?, word(data, 8 + list * 12)?, word(data, list * 12)?, 0x18 + list * 4)
            } else if list < ILM_DLM + info {
                if !header_found { pos = 0x30 + 0x10 * (list - ILM_DLM); } else if cascade { pos = end.saturating_sub(0x10); }
                let bin = word(data, pos + 8)?;
                let size = word(data, pos + 4)?;
                let kind = if (bin as usize) < end && size != 0 { header_found = true; Kind::Header } else { Kind::Info((list - ILM_DLM) as u8) };
                (kind, word(data, pos)?, size, bin, pos + 12)
            } else {
                let pos = parts[1].bin as usize + 0x10 * (list - ILM_DLM - info);
                (Kind::Overlay((list - ILM_DLM - info) as u8), word(data, pos)?, word(data, pos + 4)?, word(data, pos + 8)?, pos + 12)
            };
            let reach = bin as u64 + size as u64;
            if reach > data.len() as u64 { return Err(BinError::Range(list, reach)); }
            let crc = if hw_crc != 0 { word(data, crc_at)? } else {
                // The software checksum reads one byte past the partition: the driver refuses one that ends the file.
                if reach >= data.len() as u64 { return Err(BinError::Range(list, reach)); }
                checksum(data, bin as usize, size as usize)
            };
            parts[list] = Part { kind, bin, sram, size, crc };
        }
        Ok(Image { data, write_size, version, cascade, parts, count })
    }

    pub fn parts(&self) -> &[Part] { &self.parts[..self.count] }

    /// The bytes written for a partition: its size and one more, as the driver writes them, within the file.
    pub fn payload(&self, part: &Part) -> &'a [u8] {
        let start = part.bin as usize;
        let end = (start + part.size as usize + 1).min(self.data.len());
        &self.data[start..end]
    }
}
