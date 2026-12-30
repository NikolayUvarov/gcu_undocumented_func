//! The AIC8800D80's firmware load and its radio's start (205-DRV-0141), as Linux's aicbsp (aic_bsp_8800d80.c,
//! aic_bsp_driver.c) and aic8800_fdrv (rwnx_main.c, rwnx_msg_tx.c, aicwf_8800d80.c) do them over SDIO, every step a
//! message to the boot ROM's or the firmware's debug task and its confirm. The load: a register write, the chip's
//! revision and subrevision read, the Bluetooth part (the patch table's information, the ADID and patch images, the
//! table's register writes with the Bluetooth mode put in), the Wi-Fi image at 0x120000 in 1024-byte block writes, the
//! patch area the image points to filled, the image started; a binding the firmware may ask for is answered by a hook.
//! The start: the firmware's stack started, its version, TX power and RF calibration, the MAC address, reset, version,
//! the ME configuration and channels, the MAC started, coexistence, a station interface. Facts from
//! orangepi-xunlong/linux-orangepi 3de7a14a, read for the interface only; no code taken. The image bytes are the
//! maintainer's proprietary files, read from the boot volume by the driver: none is in this repository.
use crate::bus::{self, Bad, Error, Record, Sdio};
use crate::msg::{self, Channel, Control, MeConfig, TxPower, Version};
use core::fmt::Write;

/// Where the Wi-Fi image goes and starts.
pub const RAM_FMAC_FW: u32 = 0x0012_0000;
/// The Bluetooth ADID and patch addresses when the table gives none: U01, then U02 and U03.
pub const ADID_U01: u32 = 0x0020_17E0;
pub const PATCH_U01: u32 = 0x0020_B2B0;
pub const ADID_U02: u32 = 0x0020_1940;
pub const PATCH_U02: u32 = 0x0020_B43C;
/// The first write of the load, and the words that identify the chip.
pub const FIRST_WRITE: (u32, u32) = (0x4050_0058, 0x0000_0040);
pub const CHIP_ID_ADDR: u32 = 0x4050_0000;
pub const SUBREV_ADDR: u32 = 0x0000_0004;
/// Chip revisions (bits 21:16 of the ID word) the load knows; bits 23:22 both set mark the "H" variant.
pub const REV_U01: u8 = 0x01;
pub const REV_U02: u8 = 0x03;
pub const REV_U03: u8 = 0x07;
/// The image's pointers: the configuration base, the patch structure, the patch buffer; and its version word.
pub const PATCH_CONFIG_PTR: u32 = RAM_FMAC_FW + 0x198;
pub const PATCH_STRUCT_PTR: u32 = RAM_FMAC_FW + 0x198 + 8;
pub const PATCH_BUFFER_PTR: u32 = RAM_FMAC_FW + 0x198 + 12;
pub const VERSION_ADDR: u32 = RAM_FMAC_FW + 0x1C;
/// Images newer than this name their patch buffer; older ones take it at PATCH_BUFFER_OLD.
pub const NEW_PATCH_BUFFER: u32 = 0x0609_0100;
pub const PATCH_BUFFER_OLD: u32 = 0x0016_F800;
/// The patch structure: magic words, the pairs' start and count, four blocks (their sizes cleared).
pub const PATCH_MAGIC: u32 = 0x4843_5450;
pub const PATCH_MAGIC_2: u32 = 0x5054_4348;
pub const PATCH_PAIR_START: u32 = 4;
pub const PATCH_MAGIC_2_AT: u32 = 8;
pub const PATCH_PAIR_COUNT: u32 = 12;
pub const PATCH_BLOCK_SIZE: u32 = 48;
/// The pairs aicbsp puts there over SDIO (A-MSDU receive on): offset from the configuration base, value.
pub const PATCHES_SDIO: [(u32, u32); 1] = [(0x0170, 0x0100_000A)];
/// One block write's bytes.
pub const CHUNK: usize = msg::BLOCK_WRITE_MAX;

/// The chip as the load reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chip { pub rev: u8, pub subrev: u8, pub h: bool }

/// The chip from its ID word (at CHIP_ID_ADDR) and subrevision word (at SUBREV_ADDR); a revision the load does not know
/// is refused.
pub fn chip(id: u32, subrev: u32) -> Result<Chip, Bad> {
    let rev = (id >> 16) as u8 & 0x3F;
    if !matches!(rev, REV_U01 | REV_U02 | REV_U03) { return Err(Bad::Field("chip revision", rev as u32)); }
    Ok(Chip { rev, subrev: (subrev >> 4) as u8, h: (id >> 16) as u8 & 0xC0 == 0xC0 })
}

/// The files of one chip, under the firmware directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Firmware { pub adid: &'static str, pub patch: &'static str, pub table: &'static str, pub ext: Option<&'static str>, pub wifi: &'static str, pub rf_test: &'static str }

/// aicbsp's SDIO file lists: the "H" chip, U01, U02 and U03 (U03 takes U02's files).
pub fn firmware(chip: Chip) -> Firmware {
    let u02 = Firmware {
        adid: "aic8800d80/fw_adid_8800d80_u02.bin", patch: "aic8800d80/fw_patch_8800d80_u02.bin",
        table: "aic8800d80/fw_patch_table_8800d80_u02.bin", ext: Some("aic8800d80/fw_patch_8800d80_u02_ext"),
        wifi: "aic8800d80/fmacfw_8800d80_u02.bin", rf_test: "aic8800d80/lmacfw_rf_8800d80_u02.bin",
    };
    if chip.h { return Firmware { wifi: "aic8800d80/fmacfw_8800d80_h_u02.bin", ..u02 }; }
    if chip.rev == REV_U01 {
        return Firmware {
            adid: "aic8800d80/fw_adid_8800d80.bin", patch: "aic8800d80/fw_patch_8800d80.bin",
            table: "aic8800d80/fw_patch_table_8800d80.bin", ext: None, wifi: "aic8800d80/fmacfw_8800d80.bin",
            rf_test: "aic8800d80/lmacfw_rf_8800d80.bin",
        };
    }
    u02
}

/// The Bluetooth images' addresses unless the table says otherwise.
pub fn bt_addresses(chip: Chip) -> (u32, u32) { if chip.rev == REV_U01 { (ADID_U01, PATCH_U01) } else { (ADID_U02, PATCH_U02) } }

/// The block writes of an image of `size` bytes at `address`: 1024 bytes each, the last the rest.
pub fn chunks(address: u32, size: usize) -> impl Iterator<Item = (u32, core::ops::Range<usize>)> {
    (0..size).step_by(CHUNK).map(move |at| (address + at as u32, at..(at + CHUNK).min(size)))
}

/// The patch table: a 16-byte tag, then entries of a 16-byte name, a type, a count of pairs and the pairs (address, value).
pub const TABLE_TAG: &[u8] = b"AICBT_PT_TAG\0";
pub const ENTRY_HEADER: usize = 24;
pub const KIND_INF: u32 = 0;
pub const KIND_TRAP: u32 = 1;
pub const KIND_B4: u32 = 2;
pub const KIND_BTMODE: u32 = 3;
pub const KIND_PWRON: u32 = 4;
pub const KIND_AF: u32 = 5;
pub const KIND_VER: u32 = 6;
/// The most entries and pairs a table may have here.
pub const TABLE_ENTRIES_MAX: usize = 64;
pub const TABLE_PAIRS_MAX: usize = 4096;

/// One entry of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry<'a> { pub name: &'a [u8], pub kind: u32, pub pairs: &'a [u8] }

impl Entry<'_> {
    pub fn count(&self) -> usize { self.pairs.len() / 8 }
    pub fn pair(&self, k: usize) -> (u32, u32) { (msg::u32_at(self.pairs, 8 * k), msg::u32_at(self.pairs, 8 * k + 4)) }
}

/// A table whose entries were all found inside its bytes.
#[derive(Clone, Copy, Debug)]
pub struct Table<'a> { bytes: &'a [u8], pub entries: usize }

/// The table in `bytes`, its tag and every entry's bounds checked.
pub fn table(bytes: &[u8]) -> Result<Table<'_>, Bad> {
    if bytes.len() < 16 || &bytes[..TABLE_TAG.len()] != TABLE_TAG { return Err(Bad::Field("patch table tag", 0)); }
    let (mut at, mut entries, mut pairs) = (16, 0, 0);
    while at < bytes.len() {
        if at + ENTRY_HEADER > bytes.len() { return Err(Bad::Overrun(at, ENTRY_HEADER)); }
        let count = msg::u32_at(bytes, at + 20) as usize;
        pairs += count;
        entries += 1;
        if entries > TABLE_ENTRIES_MAX || pairs > TABLE_PAIRS_MAX { return Err(Bad::Field("patch table size", pairs as u32)); }
        let length = ENTRY_HEADER + 8 * count;
        if at + length > bytes.len() { return Err(Bad::Overrun(at, length)); }
        at += length;
    }
    Ok(Table { bytes, entries })
}

impl<'a> Table<'a> {
    pub fn iter(&self) -> impl Iterator<Item = Entry<'a>> + 'a {
        let bytes = self.bytes;
        let mut at = 16;
        core::iter::from_fn(move || {
            if at >= bytes.len() { return None; }
            let count = msg::u32_at(bytes, at + 20) as usize;
            let entry = Entry { name: &bytes[at..at + 16], kind: msg::u32_at(bytes, at + 16), pairs: &bytes[at + ENTRY_HEADER..at + ENTRY_HEADER + 8 * count] };
            at += ENTRY_HEADER + 8 * count;
            Some(entry)
        })
    }
}

/// The most extra patch files.
pub const EXT_MAX: usize = 8;

/// What the table's first entry, when of KIND_INF, says: the images' addresses and the extra patches (id, address).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatchInfo { pub adid: u32, pub patch: u32, pub ext: [(u32, u32); EXT_MAX], pub ext_count: usize }

/// aicbsp's reading: the INF entry's pairs 0 to 3 lie over (ADID pointer, ADID address), (patch pointer, patch
/// address), (reset), (ADID flag); with more than four pairs the fifth is (extra-patch pointer, their count) and their
/// (id, address) pairs follow.
pub fn patch_info(table: &Table, adid: u32, patch: u32) -> Result<PatchInfo, Bad> {
    let mut info = PatchInfo { adid, patch, ext: [(0, 0); EXT_MAX], ext_count: 0 };
    let Some(first) = table.iter().next() else { return Ok(info) };
    if first.kind != KIND_INF { return Ok(info); }
    let count = first.count();
    if count >= 1 { info.adid = first.pair(0).1; }
    if count >= 2 { info.patch = first.pair(1).1; }
    if count > 4 {
        let ext = first.pair(4).1 as usize;
        if ext > EXT_MAX || 5 + ext > count { return Err(Bad::Field("extra patches", ext as u32)); }
        for k in 0..ext { info.ext[k] = first.pair(5 + k); }
        info.ext_count = ext;
    }
    Ok(info)
}

/// The Bluetooth settings aicbsp puts into the BTMODE entry's values (pairs 0 to 8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bt { pub hwinfo: i32, pub mode: u32, pub port: u32, pub uart_baud: u32, pub uart_flow: u32, pub lpm: u32, pub tx_power: u32 }

impl Bt {
    /// aicbsp's defaults for the D80 over SDIO: no hardware info, Wi-Fi and Bluetooth sharing the antenna, UART at 1.5
    /// Mbit/s with flow control, low power on, its TX power levels.
    pub const DEFAULT: Bt = Bt { hwinfo: -1, mode: 5, port: 2, uart_baud: 1_500_000, uart_flow: 1, lpm: 1, tx_power: 0x0000_6F2F };
    /// The value written by pair `k` of the BTMODE entry.
    pub fn value(&self, k: usize, table: u32) -> u32 {
        match k {
            0 => (self.hwinfo < 0) as u32, 1 => self.hwinfo as u32, 2 => 0, 3 => self.mode, 4 => self.port, 5 => self.uart_baud,
            6 => self.uart_flow, 7 => self.lpm, 8 => self.tx_power, _ => table,
        }
    }
}
pub const BTMODE_PAIRS: usize = 9;

/// The firmware files, by name under the firmware directory, read in pieces.
pub trait Files {
    /// The file's size; none when it is missing.
    fn size(&mut self, name: &str) -> Option<usize>;
    /// `out.len()` bytes of the file from `offset`; false when they could not be read.
    fn read(&mut self, name: &str, offset: usize, out: &mut [u8]) -> bool;
}

/// The load's choices beyond aicbsp's defaults.
pub struct Options<'a> {
    pub patches: &'a [(u32, u32)],
    pub bt: Bt,
    /// The answer to the firmware's binding request (DBG_BINDING_IND's 16 bytes); none refuses such a firmware.
    pub binding: Option<&'a dyn Fn(&[u8; 16]) -> Option<[u8; 16]>>,
    /// INTR_TO_DEVICE's HOST_READY at the end, as aicbsp with CONFIG_SDIO_PWRCTRL.
    pub host_ready: bool,
}

impl Options<'_> {
    pub const DEFAULT: Options<'static> = Options { patches: &PATCHES_SDIO, bt: Bt::DEFAULT, binding: None, host_ready: true };
}

/// A step done, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step<'a> {
    Chip(Chip, u32, u32),
    Info(PatchInfo),
    Uploaded(&'a str, u32, usize),
    TableWrites(usize),
    PatchArea { config: u32, area: u32, buffer: u32, version: u32 },
    Started(u32),
    Binding(bool),
    /// A firmware message during the load that is not a confirm awaited (its id).
    Stray(u16),
    Print(&'a [u8]),
    Ready,
}

/// Why the load stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError<F> {
    Bus(Error<F>),
    /// A confirm too short for its fields.
    Confirm(u16, Bad),
    Chip(Bad),
    Missing(Missing),
    Table(Bad),
    /// The firmware asked for a binding and no hook answered, or it refused the answer (its status).
    Binding(Option<u8>),
}

/// A file the load needed and did not get.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing { Adid, Patch, Table, Wifi, Ext(u32), Read(usize) }

impl<F> From<Error<F>> for LoadError<F> { fn from(e: Error<F>) -> Self { LoadError::Bus(e) } }

/// What the load leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Booted { pub chip: Chip, pub firmware: Firmware, pub version: u32, pub boot_status: u32, pub bound: bool }

// The load's state across its calls: a binding the firmware asked for.
struct Loading { binding: Option<[u8; 16]> }

// One request and its confirm; the binding indication and the firmware's text noted, other messages logged as stray.
fn call<S: Sdio>(ctl: &mut Control<S>, state: &mut Loading, log: &mut dyn FnMut(Step<'_>), id: u16, param: &[u8], cfm: &mut [u8]) -> Result<usize, LoadError<S::Fault>> {
    let binding = &mut state.binding;
    let mut other = |record: Record<'_>| match record {
        Record::Message(bytes) => match msg::message(bytes) {
            Ok(m) if m.id == msg::DBG_BINDING_IND => { if let Ok(data) = msg::binding_ind(m.param) { *binding = Some(data); } }
            Ok(m) => log(Step::Stray(m.id)),
            Err(_) => log(Step::Stray(0xFFFF)),
        },
        Record::Print(text) => log(Step::Print(text)),
        _ => {}
    };
    Ok(ctl.call(id, param, cfm, &mut other)?)
}

fn read_word<S: Sdio>(ctl: &mut Control<S>, state: &mut Loading, log: &mut dyn FnMut(Step<'_>), address: u32) -> Result<u32, LoadError<S::Fault>> {
    let mut cfm = [0u8; 8];
    let n = call(ctl, state, log, msg::DBG_MEM_READ_REQ, &msg::mem_read(address), &mut cfm)?;
    msg::mem_read_cfm(&cfm[..n.min(8)]).map(|(_, value)| value).map_err(|bad| LoadError::Confirm(msg::DBG_MEM_READ_CFM, bad))
}

fn write_word<S: Sdio>(ctl: &mut Control<S>, state: &mut Loading, log: &mut dyn FnMut(Step<'_>), address: u32, value: u32) -> Result<(), LoadError<S::Fault>> {
    call(ctl, state, log, msg::DBG_MEM_WRITE_REQ, &msg::mem_write(address, value), &mut [])?;
    Ok(())
}

// File `name` (its absence `missing`) in block writes from `address`, read a chunk at a time.
fn upload<S: Sdio, F: Files>(ctl: &mut Control<S>, files: &mut F, state: &mut Loading, log: &mut dyn FnMut(Step<'_>), name: &str, missing: Missing, address: u32) -> Result<(), LoadError<S::Fault>> {
    let size = files.size(name).filter(|&size| size > 0).ok_or(LoadError::Missing(missing))?;
    let mut chunk = [0u8; CHUNK];
    let mut count = 0;
    for (at, range) in chunks(address, size) {
        let piece = &mut chunk[..range.len()];
        if !files.read(name, range.start, piece) { return Err(LoadError::Missing(Missing::Read(range.start))); }
        let param = msg::mem_block_write(at, piece).map_err(LoadError::Table)?;
        call(ctl, state, log, msg::DBG_MEM_BLOCK_WRITE_REQ, &param, &mut [])?;
        count += 1;
    }
    log(Step::Uploaded(name, address, count));
    Ok(())
}

// A name of at most 96 bytes built in place.
struct Name { bytes: [u8; 96], length: usize }
impl Write for Name {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let end = self.length + s.len();
        if end > self.bytes.len() { return Err(core::fmt::Error); }
        self.bytes[self.length..end].copy_from_slice(s.as_bytes());
        self.length = end;
        Ok(())
    }
}

/// The firmware loaded and started as aicbsp_8800d80_fw_init does, after `bus::init` and `bus::wake`; the patch table
/// is read whole into `table_buffer`.
pub fn load<S: Sdio, F: Files>(ctl: &mut Control<S>, files: &mut F, options: &Options, table_buffer: &mut [u8], log: &mut dyn FnMut(Step<'_>)) -> Result<Booted, LoadError<S::Fault>> {
    let mut state = Loading { binding: None };
    let s = &mut state;
    write_word(ctl, s, log, FIRST_WRITE.0, FIRST_WRITE.1)?;
    let id = read_word(ctl, s, log, CHIP_ID_ADDR)?;
    let subrev = read_word(ctl, s, log, SUBREV_ADDR)?;
    let chip = chip(id, subrev).map_err(LoadError::Chip)?;
    log(Step::Chip(chip, id, subrev));
    let names = firmware(chip);

    // Bluetooth: the table's information first, then the two images, the extra patches, the table's writes.
    let (adid, patch) = bt_addresses(chip);
    let size = files.size(names.table).ok_or(LoadError::Missing(Missing::Table))?;
    if size > table_buffer.len() { return Err(LoadError::Table(Bad::Field("patch table length", size as u32))); }
    if !files.read(names.table, 0, &mut table_buffer[..size]) { return Err(LoadError::Missing(Missing::Read(0))); }
    let table = table(&table_buffer[..size]).map_err(LoadError::Table)?;
    let info = patch_info(&table, adid, patch).map_err(LoadError::Table)?;
    log(Step::Info(info));
    upload(ctl, files, s, log, names.adid, Missing::Adid, info.adid)?;
    upload(ctl, files, s, log, names.patch, Missing::Patch, info.patch)?;
    for &(ext, address) in &info.ext[..info.ext_count] {
        let mut name = Name { bytes: [0; 96], length: 0 };
        let prefix = names.ext.ok_or(LoadError::Missing(Missing::Ext(ext)))?;
        write!(name, "{prefix}{ext}.bin").map_err(|_| LoadError::Missing(Missing::Ext(ext)))?;
        let text = core::str::from_utf8(&name.bytes[..name.length]).map_err(|_| LoadError::Missing(Missing::Ext(ext)))?;
        upload(ctl, files, s, log, text, Missing::Ext(ext), address)?;
    }
    let mut writes = 0;
    for entry in table.iter() {
        if entry.kind == KIND_VER { continue; }
        if entry.kind == KIND_BTMODE && entry.count() < BTMODE_PAIRS { return Err(LoadError::Table(Bad::Field("BTMODE pairs", entry.count() as u32))); }
        for k in 0..entry.count() {
            let (address, value) = entry.pair(k);
            let value = if entry.kind == KIND_BTMODE { options.bt.value(k, value) } else { value };
            write_word(ctl, s, log, address, value)?;
            writes += 1;
        }
        // aicbsp waits 500 µs after the power-on entry.
        if entry.kind == KIND_PWRON { ctl.sdio.pause(500_000); }
    }
    log(Step::TableWrites(writes));

    // Wi-Fi: the image, its patch area, its start.
    upload(ctl, files, s, log, names.wifi, Missing::Wifi, RAM_FMAC_FW)?;
    let config = read_word(ctl, s, log, PATCH_CONFIG_PTR)?;
    let area = read_word(ctl, s, log, PATCH_STRUCT_PTR)?;
    let version = read_word(ctl, s, log, VERSION_ADDR)?;
    let buffer = if version > NEW_PATCH_BUFFER { read_word(ctl, s, log, PATCH_BUFFER_PTR)? } else { PATCH_BUFFER_OLD };
    log(Step::PatchArea { config, area, buffer, version });
    write_word(ctl, s, log, area, PATCH_MAGIC)?;
    write_word(ctl, s, log, area + PATCH_MAGIC_2_AT, PATCH_MAGIC_2)?;
    write_word(ctl, s, log, area + PATCH_PAIR_START, buffer)?;
    write_word(ctl, s, log, area + PATCH_PAIR_COUNT, options.patches.len() as u32)?;
    for (k, &(offset, value)) in options.patches.iter().enumerate() {
        write_word(ctl, s, log, buffer + 8 * k as u32, offset.wrapping_add(config))?;
        write_word(ctl, s, log, buffer + 8 * k as u32 + 4, value)?;
    }
    for k in 0..4 { write_word(ctl, s, log, area + PATCH_BLOCK_SIZE + 4 * k, 0)?; }
    let mut cfm = [0u8; 4];
    let n = call(ctl, s, log, msg::DBG_START_APP_REQ, &msg::start_app(RAM_FMAC_FW, msg::START_APP_AUTO), &mut cfm)?;
    let boot_status = msg::start_app_cfm(&cfm[..n.min(4)]).map_err(|bad| LoadError::Confirm(msg::DBG_START_APP_CFM, bad))?;
    log(Step::Started(boot_status));

    // A binding the firmware asked for, answered by the hook.
    let bound = match s.binding {
        None => false,
        Some(data) => {
            let answer = options.binding.and_then(|hook| hook(&data)).ok_or(LoadError::Binding(None))?;
            let mut cfm = [0u8; 1];
            let n = call(ctl, s, log, msg::DBG_BINDING_REQ, &msg::binding(&answer), &mut cfm)?;
            let status = msg::status_cfm(&cfm[..n.min(1)]).map_err(|bad| LoadError::Confirm(msg::DBG_BINDING_CFM, bad))?;
            if status != 0 { return Err(LoadError::Binding(Some(status))); }
            log(Step::Binding(true));
            true
        }
    };
    if options.host_ready { ctl.sdio.write_byte(bus::WLAN, bus::INTR_TO_DEVICE, bus::HOST_READY).map_err(|f| LoadError::Bus(Error::Bus(f)))?; }
    log(Step::Ready);
    Ok(Booted { chip, firmware: names, version, boot_status, bound })
}

/// The radio's start as aic8800_fdrv's probe and its first interface do it.
pub struct RadioConfig<'a> {
    pub tx_power: TxPower,
    /// The xtal trims of the user configuration (aic_userconfig_8800d80.txt), none by default.
    pub xtal: Option<(u8, u8)>,
    pub me: MeConfig,
    pub two: &'a [Channel],
    pub five: &'a [Channel],
    /// A MAC address of the board's own, else the chip's (MM_GET_MAC_ADDR).
    pub mac: Option<[u8; 6]>,
    /// MM_SET_COEX_REQ at the station's start (Linux on Allwinner builds with CONFIG_COEX).
    pub coex: bool,
}

/// The radio as started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Radio { pub five_ghz: bool, pub vendor_info: u8, pub version: [u8; 63], pub version_len: usize, pub chip_mac: [u8; 6], pub mac: [u8; 6], pub lmac: Version, pub calib: [u32; 4], pub vif: u8, pub awake: bool }

/// Why the start stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartError<F> {
    Bus(Error<F>),
    Confirm(u16, Bad),
    Request(Bad),
    /// MM_ADD_IF_CFM's status.
    Interface(u8),
}
impl<F> From<Error<F>> for StartError<F> { fn from(e: Error<F>) -> Self { StartError::Bus(e) } }
impl<F> From<Bad> for StartError<F> { fn from(bad: Bad) -> Self { StartError::Request(bad) } }

/// 2.4 GHz channels 1 to 13 and the 5 GHz channels Linux's table starts with (36 to 64, 100 to 144, 149 to 165).
pub const CHANNELS_2G4: [u8; 13] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13];
pub const CHANNELS_5G: [u8; 25] = [36, 40, 44, 48, 52, 56, 60, 64, 100, 104, 108, 112, 116, 120, 124, 128, 132, 136, 140, 144, 149, 153, 157, 161, 165];

/// `numbers` as the firmware's channels at `tx_power` dBm, into `out`; how many.
pub fn channels(numbers: &[u8], tx_power: i8, out: &mut [Channel]) -> usize {
    let n = numbers.len().min(out.len());
    for (slot, &number) in out.iter_mut().zip(numbers) {
        let freq = msg::frequency(number);
        *slot = Channel { freq, band: if freq < 3000 { msg::BAND_2G4 } else { msg::BAND_5G }, flags: 0, tx_power };
    }
    n
}

/// Where the radio's start stands, for a caller that reads the registers between its steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Function 1 given 512-byte blocks and enabled again, as aic8800_fdrv's probe does.
    Enabled,
    /// Byte mode off and the wake word given: the sleep register (INTR_PENDING) PROBE_WAKE_NS later.
    Woken(u8),
    /// The interrupts on, then the wake word before the first message: the polls until the chip took it.
    Ready(Option<u32>),
    /// The first request (MM_SET_STACK_START_REQ) confirmed, or not.
    First(bool),
}

/// The probe's wait between its wake word and its read of the sleep register (aicwf_sdiov3_func_init's mdelay(5)).
pub const PROBE_WAKE_NS: u64 = 5_000_000;

/// The radio started after `load`: the bus woken again, then each message and its confirm in aic8800_fdrv's order.
/// Unsolicited messages meanwhile are counted as stray.
pub fn start<S: Sdio>(ctl: &mut Control<S>, config: &RadioConfig, stray: &mut u32) -> Result<Radio, StartError<S::Fault>> {
    start_observed(ctl, config, stray, &mut |_, _| {})
}

/// `start`, with `look` called at each `Stage` so a caller can read the registers there.
pub fn start_observed<S: Sdio>(ctl: &mut Control<S>, config: &RadioConfig, stray: &mut u32, look: &mut dyn FnMut(&mut Control<S>, Stage)) -> Result<Radio, StartError<S::Fault>> {
    let bus_fault = |f| StartError::Bus(Error::Bus(f));
    // Function 1 set up again as aic8800_fdrv's probe does after aicbsp's load (aicwf_sdiov3_func_init).
    ctl.sdio.set_block_size(bus::WLAN, bus::BLOCK as u16).map_err(bus_fault)?;
    ctl.sdio.enable(bus::WLAN).map_err(bus_fault)?;
    look(ctl, Stage::Enabled);
    ctl.sdio.write_byte(bus::WLAN, bus::BYTEMODE_ENABLE, bus::NO_BYTE_MODE).map_err(bus_fault)?;
    ctl.sdio.write_byte(bus::WLAN, bus::INTR_TO_DEVICE, bus::WAKE).map_err(bus_fault)?;
    ctl.sdio.pause(PROBE_WAKE_NS);
    let sleep = ctl.sdio.read_byte(bus::WLAN, bus::INTR_PENDING).map_err(bus_fault)?;
    look(ctl, Stage::Woken(sleep));
    // A chip that does not show awake is woken as aicbsp does, and only noted, as Linux only logs it.
    let awake = sleep & bus::AWAKE != 0 || match bus::wake(&mut ctl.sdio) { Ok(()) => true, Err(Error::Asleep(_)) => false, Err(e) => return Err(e.into()) };
    // Its bus start turns the interrupts on; its power control gives the wake word before the first message.
    bus::interrupts(&mut ctl.sdio)?;
    let taken = bus::wake_taken(&mut ctl.sdio)?;
    look(ctl, Stage::Ready(taken));
    let mut other = |_: Record<'_>| *stray += 1;
    let mut cfm = [0u8; msg::E2A_PARAM_MAX];
    let mut ask = |ctl: &mut Control<S>, id: u16, param: &[u8], cfm: &mut [u8]| ctl.call(id, param, cfm, &mut other);

    let first = ask(ctl, msg::MM_SET_STACK_START_REQ, &msg::stack_start(true, false, msg::STACK_VENDOR_D80, false), &mut cfm);
    look(ctl, Stage::First(first.is_ok()));
    let n = first?;
    let (five_ghz, vendor_info) = msg::stack_start_cfm(&cfm[..n.min(cfm.len())]).map_err(|b| StartError::Confirm(msg::MM_SET_STACK_START_CFM, b))?;
    let n = ask(ctl, msg::MM_GET_FW_VERSION_REQ, &msg::fw_version(), &mut cfm)?;
    let text = msg::fw_version_cfm(&cfm[..n.min(cfm.len())]).map_err(|b| StartError::Confirm(msg::MM_GET_FW_VERSION_CFM, b))?;
    let mut version = [0u8; 63];
    version[..text.len()].copy_from_slice(text);
    let version_len = text.len();
    if config.tx_power.enable { ask(ctl, msg::MM_SET_TXPWR_IDX_LVL_REQ, &config.tx_power.encode(), &mut cfm)?; }
    let (xtal, fine) = config.xtal.unwrap_or((0, 0));
    let n = ask(ctl, msg::MM_SET_RF_CALIB_REQ, &msg::rf_calib(xtal, fine), &mut cfm)?;
    let calib = msg::rf_calib_cfm(&cfm[..n.min(cfm.len())]).map_err(|b| StartError::Confirm(msg::MM_SET_RF_CALIB_CFM, b))?;
    let n = ask(ctl, msg::MM_GET_MAC_ADDR_REQ, &msg::mac_addr(), &mut cfm)?;
    let chip_mac = msg::mac_addr_cfm(&cfm[..n.min(cfm.len())]).map_err(|b| StartError::Confirm(msg::MM_GET_MAC_ADDR_CFM, b))?;
    let mac = config.mac.unwrap_or(chip_mac);
    ask(ctl, msg::MM_RESET_REQ, &[], &mut cfm)?;
    let n = ask(ctl, msg::MM_VERSION_REQ, &[], &mut cfm)?;
    let lmac = msg::version_cfm(&cfm[..n.min(cfm.len())]).map_err(|b| StartError::Confirm(msg::MM_VERSION_CFM, b))?;
    ask(ctl, msg::ME_CONFIG_REQ, &config.me.encode(), &mut cfm)?;
    ask(ctl, msg::ME_CHAN_CONFIG_REQ, &msg::chan_config(config.two, config.five)?, &mut cfm)?;
    ask(ctl, msg::MM_START_REQ, &msg::start(300, 20), &mut cfm)?;
    if config.coex { ask(ctl, msg::MM_SET_COEX_REQ, &msg::coex(false, true), &mut cfm)?; }
    let n = ask(ctl, msg::MM_ADD_IF_REQ, &msg::add_if(msg::IF_STA, mac, false), &mut cfm)?;
    let (status, vif) = msg::add_if_cfm(&cfm[..n.min(cfm.len())]).map_err(|b| StartError::Confirm(msg::MM_ADD_IF_CFM, b))?;
    if status != 0 { return Err(StartError::Interface(status)); }
    Ok(Radio { five_ghz, vendor_info, version, version_len, chip_mac, mac, lmac, calib, vif, awake })
}
