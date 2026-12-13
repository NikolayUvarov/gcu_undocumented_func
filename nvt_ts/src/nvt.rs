//! Novatek's NT36xxx touch controllers over SPI, as Xiaomi's frost kernel drives the POCO C40's NT36525B
//! (drivers/soc/jlq/touchscreen/novatek: nt36xxx.c, nt36xxx_fw_update.c, nt36xxx_mem_map.h): a 128-byte window of the
//! chip's memory chosen by a page command (0xFF, address bits 22:15 and 14:7), a write with the offset's top bit set, a
//! read with it clear and one dummy byte; the chip told apart by its trim ID; its firmware written into SRAM after a boot
//! loader reset, checked by its hardware CRC or by the partitions' checksums, and its reset state and information read
//! from the event buffer. No `mind` here: tests/nvt_ts_host.rs.
#![allow(dead_code)]
use crate::fw::{Image, Part};

pub const CHIP_VER_TRIM_ADDR: u32 = 0x3F004;
pub const CHIP_VER_TRIM_OLD_ADDR: u32 = 0x1F64E;
pub const ENG_RST_ADDR: u32 = 0x7F_FF80;
pub const EVENT_HOST_CMD: u32 = 0x50;
pub const EVENT_HANDSHAKE: u32 = 0x51;
pub const EVENT_RESET_COMPLETE: u32 = 0x60;
pub const EVENT_FWINFO: u32 = 0x78;
pub const RESET_STATE_INIT: u8 = 0xA0;
pub const RESET_STATE_NORMAL_RUN: u8 = 0xA3;
pub const RESET_STATE_MAX: u8 = 0xAF;
/// Bytes of SRAM written in one transfer after its page command (the frost driver's is 63 KiB; any length works).
pub const CHUNK: usize = 1024;
/// The fewest bytes of a transfer: a read's command and dummy byte.
pub const OVERHEAD: usize = 2;

/// The addresses a chip's firmware download and reports use (nt36xxx_mem_map.h); 0 where the map has none.
#[derive(Debug, PartialEq, Eq)]
pub struct Map {
    pub name: &'static str,
    pub event_buf: u32,
    pub boot_rdy: u32,
    pub por_cd: u32,
    pub tx_auto_copy_en: u32,
    pub spi_dma_tx_info: u32,
    pub ilm_length: u32,
    pub dlm_length: u32,
    pub ilm_des: u32,
    pub dlm_des: u32,
    pub g_ilm_checksum: u32,
    pub g_dlm_checksum: u32,
    pub r_ilm_checksum: u32,
    pub bld_crc_en: u32,
    /// 0: none (checksums read back), 1: lengths of two bytes, 2: of three.
    pub hw_crc: u8,
}

const NONE: Map = Map { name: "", event_buf: 0, boot_rdy: 0, por_cd: 0, tx_auto_copy_en: 0, spi_dma_tx_info: 0, ilm_length: 0, dlm_length: 0,
    ilm_des: 0, dlm_des: 0, g_ilm_checksum: 0, g_dlm_checksum: 0, r_ilm_checksum: 0, bld_crc_en: 0, hw_crc: 0 };
// The bootloader's CRC registers of the chips with three-byte lengths (NT36523, NT36526, NT36675).
const CRC3: Map = Map { boot_rdy: 0x3F10D, ilm_length: 0x3F118, dlm_length: 0x3F130, ilm_des: 0x3F128, dlm_des: 0x3F12C,
    g_ilm_checksum: 0x3F100, g_dlm_checksum: 0x3F104, r_ilm_checksum: 0x3F120, bld_crc_en: 0x3F30E, hw_crc: 2, ..NONE };
pub static NT36523: Map = Map { name: "NT36523", event_buf: 0x2FE00, tx_auto_copy_en: 0x3F7E8, spi_dma_tx_info: 0x3F7F1, ..CRC3 };
pub static NT36526: Map = Map { name: "NT36526", event_buf: 0x22D00, ..CRC3 };
pub static NT36675: Map = Map { name: "NT36675", event_buf: 0x22D00, ..CRC3 };
pub static NT36672A: Map = Map { name: "NT36672A", event_buf: 0x21C00, hw_crc: 1, ..CRC3 };
pub static NT36772: Map = Map { name: "NT36772", event_buf: 0x11E00, boot_rdy: 0x1F141, por_cd: 0x1F61C, r_ilm_checksum: 0x1BF00, ..NONE };
pub static NT36525: Map = Map { name: "NT36525", event_buf: 0x11A00, boot_rdy: 0x1F141, por_cd: 0x1F61C, r_ilm_checksum: 0x1BF00, ..NONE };
pub static NT36676F: Map = Map { name: "NT36676F", event_buf: 0x11A00, ..NONE };

/// The trim IDs nt36xxx_mem_map.h lists, in its order (the first match wins): the ID's six bytes, which of them count.
pub static TRIM: [([u8; 6], [bool; 6], &Map); 32] = {
    const T: bool = true;
    const F: bool = false;
    const N: [bool; 6] = [T, F, F, T, T, T];
    const A: [bool; 6] = [F, F, F, T, T, T];
    const O: [bool; 6] = [T, T, F, T, T, T];
    [
        ([0x0D, 0xFF, 0xFF, 0x72, 0x66, 0x03], N, &NT36675), ([0x20, 0xFF, 0xFF, 0x72, 0x66, 0x03], N, &NT36675),
        ([0x00, 0xFF, 0xFF, 0x80, 0x66, 0x03], N, &NT36675), ([0x0C, 0xFF, 0xFF, 0x25, 0x65, 0x03], N, &NT36672A),
        ([0x0E, 0xFF, 0xFF, 0x72, 0x66, 0x03], N, &NT36675), ([0x20, 0xFF, 0xFF, 0x23, 0x65, 0x03], N, &NT36523),
        ([0x0C, 0xFF, 0xFF, 0x23, 0x65, 0x03], N, &NT36523), ([0x0B, 0xFF, 0xFF, 0x23, 0x65, 0x03], N, &NT36523),
        ([0x0A, 0xFF, 0xFF, 0x23, 0x65, 0x03], N, &NT36523), ([0xFF, 0xFF, 0xFF, 0x23, 0x65, 0x03], A, &NT36523),
        ([0x0C, 0xFF, 0xFF, 0x72, 0x66, 0x03], N, &NT36675), ([0xFF, 0xFF, 0xFF, 0x26, 0x65, 0x03], A, &NT36526),
        ([0xFF, 0xFF, 0xFF, 0x75, 0x66, 0x03], A, &NT36675), ([0x0B, 0xFF, 0xFF, 0x72, 0x66, 0x03], N, &NT36672A),
        ([0x0B, 0xFF, 0xFF, 0x82, 0x66, 0x03], N, &NT36672A), ([0x0B, 0xFF, 0xFF, 0x25, 0x65, 0x03], N, &NT36672A),
        ([0x0A, 0xFF, 0xFF, 0x72, 0x65, 0x03], N, &NT36672A), ([0x0A, 0xFF, 0xFF, 0x72, 0x66, 0x03], N, &NT36672A),
        ([0x0A, 0xFF, 0xFF, 0x82, 0x66, 0x03], N, &NT36672A), ([0x0A, 0xFF, 0xFF, 0x70, 0x66, 0x03], N, &NT36672A),
        ([0x0B, 0xFF, 0xFF, 0x70, 0x66, 0x03], N, &NT36672A), ([0x0A, 0xFF, 0xFF, 0x72, 0x67, 0x03], N, &NT36672A),
        ([0x55, 0x00, 0xFF, 0x00, 0x00, 0x00], O, &NT36772), ([0x55, 0x72, 0xFF, 0x00, 0x00, 0x00], O, &NT36772),
        ([0xAA, 0x00, 0xFF, 0x00, 0x00, 0x00], O, &NT36772), ([0xAA, 0x72, 0xFF, 0x00, 0x00, 0x00], O, &NT36772),
        ([0xFF, 0xFF, 0xFF, 0x72, 0x67, 0x03], A, &NT36772), ([0xFF, 0xFF, 0xFF, 0x70, 0x66, 0x03], A, &NT36772),
        ([0xFF, 0xFF, 0xFF, 0x70, 0x67, 0x03], A, &NT36772), ([0xFF, 0xFF, 0xFF, 0x72, 0x66, 0x03], A, &NT36772),
        ([0xFF, 0xFF, 0xFF, 0x25, 0x65, 0x03], A, &NT36525), ([0xFF, 0xFF, 0xFF, 0x76, 0x66, 0x03], A, &NT36676F),
    ]
};

/// The chip a trim ID names.
pub fn chip(id: &[u8; 6]) -> Option<&'static Map> {
    TRIM.iter().find(|(want, mask, _)| (0..6).all(|i| !mask[i] || id[i] == want[i])).map(|t| t.2)
}

pub trait Spi {
    type Fault: Copy + core::fmt::Debug;
    /// One transfer of `tx`; `rx` gets the bytes received meanwhile, as far as it goes.
    fn transfer(&mut self, tx: &[u8], rx: &mut [u8]) -> Result<(), Self::Fault>;
}

pub trait Clock { fn sleep_ms(&mut self, ms: u32); }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault<F> {
    Spi(F),
    /// No trim ID of the list: (the ID read at the newer address).
    Unknown([u8; 6]),
    /// The reset state never reached the one waited for: (the last read).
    ResetState(u8),
    /// The firmware's information is broken: (version, its complement).
    Info(u8, u8),
    /// The SPI DMA's copy never ended: (the last read).
    DmaTx(u8),
    /// A partition's checksum differs: (index, the file's, the chip's).
    Checksum(usize, u32, u32),
    /// A transfer longer than the buffer.
    TooLong,
}

/// The firmware's information (event buffer + 0x78).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Info { pub version: u8, pub x_num: u8, pub y_num: u8, pub x_max: u16, pub y_max: u16, pub buttons: u8, pub kind: u8, pub pid: u16 }

impl Info {
    /// From the 38 bytes after the command byte; None when the version and its complement do not add up to 0xFF.
    pub fn parse(d: &[u8; 38]) -> Result<Self, (u8, u8)> {
        if d[0] as u16 + d[1] as u16 != 0xFF { return Err((d[0], d[1])); }
        Ok(Info { version: d[0], x_num: d[2], y_num: d[3], x_max: (d[4] as u16) << 8 | d[5] as u16, y_max: (d[6] as u16) << 8 | d[7] as u16,
            buttons: d[10], kind: d[13], pid: (d[35] as u16) << 8 | d[34] as u16 })
    }
}

pub struct Nvt<S: Spi, C: Clock> {
    pub spi: S,
    pub clock: C,
    /// SWRST_N8 and SPI_RD_FAST from the panel's tree (`novatek,swrst-n8-addr`, `novatek,spi-rd-fast-addr`; 0: none).
    pub swrst: u32,
    pub rd_fast: u32,
    tx: [u8; CHUNK + OVERHEAD],
    rx: [u8; CHUNK + OVERHEAD],
}

type R<T, F> = Result<T, Fault<F>>;

impl<S: Spi, C: Clock> Nvt<S, C> {
    pub fn new(spi: S, clock: C, swrst: u32, rd_fast: u32) -> Self { Nvt { spi, clock, swrst, rd_fast, tx: [0; CHUNK + OVERHEAD], rx: [0; CHUNK + OVERHEAD] } }

    fn send(&mut self, len: usize) -> R<(), S::Fault> {
        let (tx, rx) = (&self.tx[..len], &mut self.rx[..len]);
        self.spi.transfer(tx, rx).map_err(Fault::Spi)
    }

    /// The 128-byte window at `address`.
    pub fn set_page(&mut self, address: u32) -> R<(), S::Fault> {
        self.tx[..3].copy_from_slice(&[0xFF, (address >> 15) as u8, (address >> 7) as u8]);
        self.send(3)
    }

    /// `data` written at `address`'s offset in the window set.
    pub fn write_here(&mut self, address: u32, data: &[u8]) -> R<(), S::Fault> {
        if data.len() > CHUNK { return Err(Fault::TooLong); }
        self.tx[0] = 0x80 | (address & 0x7F) as u8;
        self.tx[1..=data.len()].copy_from_slice(data);
        self.send(data.len() + 1)
    }

    /// `out` read from `address`'s offset in the window set: the command, a dummy byte, then the data.
    pub fn read_here(&mut self, address: u32, out: &mut [u8]) -> R<(), S::Fault> {
        if out.len() > CHUNK { return Err(Fault::TooLong); }
        self.tx[..out.len() + OVERHEAD].fill(0);
        self.tx[0] = (address & 0x7F) as u8;
        self.send(out.len() + OVERHEAD)?;
        out.copy_from_slice(&self.rx[OVERHEAD..OVERHEAD + out.len()]);
        Ok(())
    }

    pub fn write(&mut self, address: u32, data: &[u8]) -> R<(), S::Fault> { self.set_page(address)?; self.write_here(address, data) }
    pub fn read(&mut self, address: u32, out: &mut [u8]) -> R<(), S::Fault> { self.set_page(address)?; self.read_here(address, out) }
    pub fn read_byte(&mut self, address: u32) -> R<u8, S::Fault> { let mut b = [0]; self.read(address, &mut b)?; Ok(b[0]) }

    /// The engineering reset, sent before the chip is identified (nvt_eng_reset).
    pub fn eng_reset(&mut self) -> R<(), S::Fault> { self.write(ENG_RST_ADDR, &[0x5A])?; self.clock.sleep_ms(1); Ok(()) }

    /// The MCU reset into its boot loader (nvt_bootloader_reset); SPI_RD_FAST turned off after it.
    pub fn bootloader_reset(&mut self) -> R<(), S::Fault> {
        self.write(self.swrst, &[0x69])?;
        self.clock.sleep_ms(5);
        if self.rd_fast != 0 { self.write(self.rd_fast, &[0x00])?; }
        Ok(())
    }

    /// The trim ID at `address` after a boot loader reset.
    pub fn trim_id(&mut self, address: u32) -> R<[u8; 6], S::Fault> {
        self.bootloader_reset()?;
        let mut id = [0; 6];
        self.read(address, &mut id)?;
        Ok(id)
    }

    /// The chip, by its trim ID at the newer address then the older one, five tries each (nvt_ts_check_chip_ver_trim).
    pub fn identify(&mut self) -> R<(&'static Map, [u8; 6]), S::Fault> {
        let mut first = None;
        for address in [CHIP_VER_TRIM_ADDR, CHIP_VER_TRIM_OLD_ADDR] {
            for _ in 0..5 {
                let id = self.trim_id(address)?;
                if let Some(map) = chip(&id) { return Ok((map, id)); }
                first.get_or_insert(id);
                self.clock.sleep_ms(10);
            }
        }
        Err(Fault::Unknown(first.unwrap_or_default()))
    }

    /// Waits for the reset state `wanted` or a later one (nvt_check_fw_reset_state): 10 tries for INIT, 50 otherwise.
    pub fn reset_state(&mut self, map: &Map, wanted: u8) -> R<u8, S::Fault> {
        let tries = if wanted == RESET_STATE_INIT { 11 } else { 51 };
        self.set_page(map.event_buf | EVENT_RESET_COMPLETE)?;
        let mut state = [0u8; 5];
        for _ in 0..tries {
            self.read_here(map.event_buf | EVENT_RESET_COMPLETE, &mut state)?;
            if (wanted..=RESET_STATE_MAX).contains(&state[0]) { return Ok(state[0]); }
            self.clock.sleep_ms(10);
        }
        Err(Fault::ResetState(state[0]))
    }

    /// The firmware's information, three tries (nvt_get_fw_info).
    pub fn info(&mut self, map: &Map) -> R<Info, S::Fault> {
        let mut last = (0, 0);
        for _ in 0..4 {
            let mut d = [0u8; 38];
            self.read(map.event_buf | EVENT_FWINFO, &mut d)?;
            match Info::parse(&d) { Ok(info) => return Ok(info), Err(pair) => last = pair }
        }
        Err(Fault::Info(last.0, last.1))
    }

    /// A partition's bytes into SRAM, a page command before each chunk (nvt_write_sram).
    fn write_part(&mut self, image: &Image, part: &Part) -> R<(), S::Fault> {
        let mut sram = part.sram;
        for chunk in image.payload(part).chunks(CHUNK) {
            self.write(sram, chunk)?;
            sram += chunk.len() as u32;
        }
        Ok(())
    }

    /// Every partition that has a size (nvt_write_firmware).
    pub fn write_firmware(&mut self, image: &Image) -> R<(), S::Fault> {
        for part in image.parts().iter().filter(|p| p.size != 0) { self.write_part(image, part)?; }
        Ok(())
    }

    // A CRC bank: the destination, the length (two or three bytes) and the golden CRC, in the bank's window.
    fn crc_bank(&mut self, map: &Map, des: u32, length: u32, golden: u32, part: &Part) -> R<(), S::Fault> {
        self.set_page(des)?;
        let s = part.sram.to_le_bytes();
        self.write_here(des, &s[..3])?;
        let n = part.size.to_le_bytes();
        let bytes = [n[0], n[1], n[2] & 0x01];
        self.write_here(length, &bytes[..if map.hw_crc == 1 { 2 } else { 3 }])?;
        self.write_here(golden, &part.crc.to_le_bytes())
    }

    /// BOOT_RDY set, and for a chip without CRC in hardware cleared again with POR_CD (nvt_boot_ready).
    pub fn boot_ready(&mut self, map: &Map) -> R<(), S::Fault> {
        self.write(map.boot_rdy, &[1])?;
        self.clock.sleep_ms(5);
        if map.hw_crc == 0 {
            self.write(map.boot_rdy, &[0])?;
            self.write(map.por_cd, &[0xA0])?;
        }
        Ok(())
    }

    /// The firmware into SRAM and the chip started on it, three tries, as nvt_download_firmware_hw_crc or
    /// nvt_download_firmware does for the chip; then its reset state INIT.
    pub fn download(&mut self, map: &Map, image: &Image) -> R<(), S::Fault> {
        let mut last = Err(Fault::ResetState(0));
        for _ in 0..3 {
            last = if map.hw_crc != 0 { self.download_hw_crc(map, image) } else { self.download_checked(map, image) };
            if last.is_ok() { break; }
        }
        last
    }

    fn download_hw_crc(&mut self, map: &Map, image: &Image) -> R<(), S::Fault> {
        self.bootloader_reset()?;
        let parts = image.parts();
        self.crc_bank(map, map.ilm_des, map.ilm_length, map.g_ilm_checksum, &parts[0])?;
        self.crc_bank(map, map.dlm_des, map.dlm_length, map.g_dlm_checksum, &parts[1])?;
        if image.cascade {
            self.write(map.tx_auto_copy_en, &[0x69])?;
            self.write_firmware(image)?;
            let mut state = 0xFF;
            for _ in 0..200 {
                state = self.read_byte(map.spi_dma_tx_info)?;
                if state == 0 { break; }
                self.clock.sleep_ms(1);
            }
            if state != 0 { return Err(Fault::DmaTx(state)); }
        } else {
            self.write_firmware(image)?;
        }
        // The boot loader's CRC on (bit 7), the reset state cleared and the firmware's CRC asked (0xAE), then boot.
        let enable = self.read_byte(map.bld_crc_en)?;
        self.write_here(map.bld_crc_en, &[enable | 0x80])?;
        self.set_page(map.event_buf)?;
        self.write_here(map.event_buf | EVENT_RESET_COMPLETE, &[0x00])?;
        self.write_here(map.event_buf | EVENT_HOST_CMD, &[0xAE])?;
        self.boot_ready(map)?;
        self.reset_state(map, RESET_STATE_INIT).map(drop)
    }

    fn download_checked(&mut self, map: &Map, image: &Image) -> R<(), S::Fault> {
        self.eng_reset()?;
        self.bootloader_reset()?;
        self.write(map.event_buf | EVENT_RESET_COMPLETE, &[0x00])?;
        self.write_firmware(image)?;
        self.boot_ready(map)?;
        self.reset_state(map, RESET_STATE_INIT)?;
        // Each partition's checksum as the chip computed it, four bytes each from R_ILM_CHECKSUM.
        let mut sums = [0u8; 4 * crate::fw::PARTS_MAX];
        let sums = &mut sums[..4 * image.count];
        self.read(map.r_ilm_checksum, sums)?;
        for (i, part) in image.parts().iter().enumerate() {
            let got = u32::from_le_bytes([sums[4 * i], sums[4 * i + 1], sums[4 * i + 2], sums[4 * i + 3]]);
            if part.size != 0 && got != part.crc { return Err(Fault::Checksum(i, part.crc, got)); }
        }
        Ok(())
    }
}
