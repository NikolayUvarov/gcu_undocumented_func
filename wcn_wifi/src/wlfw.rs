//! Qualcomm WLFW QMI client (`wlan_firmware_service_v01`, service 0x45, version 1, instance 0) (100005-MOB-0045).
//! Implements the ADRASTEA / WCN3990 bringup sequence from ISC `ath10k/qmi_wlfw_v01.{c,h}` and `icnss2`:
//! IND_REGISTER -> MSA_INFO -> MSA_READY -> CAP -> BDF_DOWNLOAD (<=6144B segments) -> CAL_REPORT -> wait FW_READY -> DMS WLAN address -> MAC_ADDR -> WLAN_CFG -> WLAN_MODE.
//! Every response's QMI result TLV (`0x02`) is verified, and MSA regions are checked to stay inside `wlan_msa`.
#![allow(dead_code)]

use crate::qcom_ipc::qmi::{self, MsgType, QmiResult, SubReader, TlvReader, TlvWriter, TxnAlloc};
use crate::qcom_ipc::qrtr::encode_instance;

pub const SERVICE_ID: u32 = 0x45;
pub const INSTANCE_WORD: u32 = encode_instance(1, 0);

pub const MSG_IND_REGISTER: u16 = 0x0020;
pub const MSG_FW_READY_IND: u16 = 0x0021;
pub const MSG_WLAN_MODE: u16 = 0x0022;
pub const DMS_SERVICE_ID: u32 = 2;
pub const MSG_DMS_GET_MAC: u16 = 0x005C;
pub const MSG_MAC_ADDR: u16 = 0x0033;
pub const MSG_WLAN_CFG: u16 = 0x0023;
pub const MSG_CAP: u16 = 0x0024;
pub const MSG_BDF_DOWNLOAD: u16 = 0x0025;
pub const MSG_CAL_REPORT: u16 = 0x0026;
pub const MSG_MSA_INFO: u16 = 0x002D;
pub const MSG_MSA_READY: u16 = 0x002E;
pub const MSG_MSA_READY_IND: u16 = 0x002B;
pub const MSG_PIN_CONNECT_RESULT_IND: u16 = 0x002C;
pub const MSG_FW_INIT_DONE_IND: u16 = 0x0038;

pub const CLIENT_ID_HOST: u32 = 0x4B4E_454C;
pub const MODE_MISSION: u32 = 0;
pub const MODE_OFF: u32 = 4;

pub const MAX_BDF_CHUNK: usize = 6144; // 0x1800 bytes per segment
pub const MAX_MSA_REGIONS: usize = 4;

/// Copy-engine pipe configuration sent in `WLAN_CFG` (0x0023).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CePipeCfg {
    pub pipe_num: u32,
    pub pipe_dir: u32, // 1 to host, 2 to target, 3 both ways, 4 host only
    pub nentries: u32,
    pub nbytes_max: u32,
    pub flags: u32,
}

/// Service-to-pipe mapping sent in `WLAN_CFG` (0x0023).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SvcPipeMap {
    pub service_id: u32,
    pub pipe_dir: u32,
    pub pipe_num: u32,
}

/// One memory region returned by `MSA_INFO` (0x002D).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MsaRegion {
    pub addr: u64,
    pub size: u32,
    pub secure_flag: u8,
}

/// Firmware and chip capabilities returned by `CAP` (0x0024).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub chip_id: u32,
    pub chip_family: u32,
    pub board_id: u32,
    pub soc_id: u32,
    pub fw_version: u32,
    pub fw_build_timestamp: [u8; 32],
    pub fw_build_id: [u8; 64],
}

impl Capabilities {
    pub const ZERO: Self = Self {
        chip_id: 0,
        chip_family: 0,
        board_id: 0xFF,
        soc_id: 0,
        fw_version: 0,
        fw_build_timestamp: [0; 32],
        fw_build_id: [0; 64],
    };

    /// Only this CAP tuple was observed with the pinned POCO C40 board file.
    pub fn frost_board(&self) -> bool {
        (self.chip_id, self.chip_family, self.board_id, self.soc_id, self.fw_version)
            == (0x0120, 0x4007, 0xff, 0x4067_0000, 0x342f_0064)
    }

    /// Formats the BDF filename (`bdwlan.bNN` when `board_id != 0xFF`, else `bdwlan.bin`).
    pub fn bdf_filename<'a>(&self, out: &'a mut [u8; 16]) -> &'a str {
        if self.board_id == 0xFF {
            let s = b"bdwlan.bin";
            out[..s.len()].copy_from_slice(s);
            return core::str::from_utf8(&out[..s.len()]).unwrap_or("bdwlan.bin");
        }
        let hex = b"0123456789abcdef";
        let b = (self.board_id & 0xFF) as usize;
        out[..8].copy_from_slice(b"bdwlan.b");
        out[8] = hex[b >> 4];
        out[9] = hex[b & 0xF];
        core::str::from_utf8(&out[..10]).unwrap_or("bdwlan.bin")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Init,
    WaitIndRegister,
    WaitMsaInfo,
    WaitMsaReady,
    WaitCap,
    NeedBdf,
    WaitBdfSegment { next_offset: usize, seg_id: u32, total_size: usize },
    NeedCalReport,
    WaitCalReport,
    WaitFwReady,
    WaitDms,
    NeedMac,
    WaitMac,
    NeedCfg,
    WaitWlanCfg,
    WaitWlanMode,
    MissionReady,
    Failed(Error),
}

/// Only phase changes advance the deadline. Unrelated modem traffic cannot keep a failed boot alive.
pub struct BootTimer {
    start: usize,
    phase_start: usize,
    phase: Stage,
    address_start: Option<usize>,
}

impl BootTimer {
    pub fn new(now: usize) -> Self {
        Self { start: now, phase_start: now, phase: Stage::Init, address_start: None }
    }

    pub fn expired(&mut self, stage: Stage, needs_dms: bool, now: usize) -> bool {
        if stage == Stage::MissionReady { return false; }
        if now.wrapping_sub(self.start) >= 60_000 { return true; }
        let waiting = if self.phase == Stage::Init { 35_000 } else { 10_000 };
        if now.wrapping_sub(self.phase_start) >= waiting { return true; }
        if stage != self.phase {
            self.phase = stage;
            self.phase_start = now;
        }
        if needs_dms || matches!(stage, Stage::WaitDms | Stage::NeedMac | Stage::WaitMac) {
            return now.wrapping_sub(*self.address_start.get_or_insert(now)) >= 10_000;
        }
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Qmi(qmi::Error),
    QmiFailure(u16, u16), // (msg_id, qmi_error)
    MissingResult,
    UnexpectedMsg(u16),
    TxnMismatch { expected: u16, got: u16 },
    MsaOutOfBounds { addr: u64, size: u32 },
    InvalidAddress,
    InvalidState,
}

impl From<qmi::Error> for Error {
    fn from(e: qmi::Error) -> Self { Self::Qmi(e) }
}

/// WLFW bringup state machine.
pub struct WlfwClient {
    txns: TxnAlloc,
    pending_txn: u16,
    mac: Option<[u8; 6]>,
    msa_base: u64,
    msa_size: u32,
    pub stage: Stage,
    pub msa_regions: [Option<MsaRegion>; MAX_MSA_REGIONS],
    pub msa_region_count: usize,
    pub cap: Capabilities,
    pub fw_ready_seen: bool,
    pub msa_ready_ind_seen: bool,
    pub pin_connect_result_seen: bool,
    pub fw_init_done_seen: bool,
}

impl WlfwClient {
    pub const fn new(msa_base: u64, msa_size: u32) -> Self {
        Self {
            txns: TxnAlloc::new(),
            pending_txn: 0,
            mac: None,
            msa_base,
            msa_size,
            stage: Stage::Init,
            msa_regions: [None; MAX_MSA_REGIONS],
            msa_region_count: 0,
            cap: Capabilities::ZERO,
            fw_ready_seen: false,
            msa_ready_ind_seen: false,
            pin_connect_result_seen: false,
            fw_init_done_seen: false,
        }
    }

    /// Step 1: encodes `IND_REGISTER` (0x0020) request into `out` (WCN3990 TLVs verified live on JR510).
    pub fn build_ind_register(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        if self.stage != Stage::Init { return Err(Error::InvalidState); }
        let txn = self.txns.next();
        let mut w = TlvWriter::new(out, MsgType::Request, txn, MSG_IND_REGISTER)?;
        w.bool(0x10, true)?; // fw_ready_enable
        w.bool(0x13, true)?; // msa_ready_enable
        w.bool(0x14, true)?; // pin_connect_result_enable
        w.u32(0x15, CLIENT_ID_HOST)?; // client_id
        w.bool(0x18, true)?; // fw_init_done_enable
        let len = w.finish()?;
        self.pending_txn = txn;
        self.stage = Stage::WaitIndRegister;
        Ok(len)
    }

    /// Step 2: encodes `MSA_INFO` (0x002D) request.
    pub fn build_msa_info(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        if self.stage != Stage::WaitMsaInfo || self.pending_txn != 0 { return Err(Error::InvalidState); }
        let txn = self.txns.next();
        let mut w = TlvWriter::new(out, MsgType::Request, txn, MSG_MSA_INFO)?;
        w.u64(0x01, self.msa_base)?;
        w.u32(0x02, self.msa_size)?;
        let len = w.finish()?;
        self.pending_txn = txn;
        self.stage = Stage::WaitMsaInfo;
        Ok(len)
    }

    /// Step 3: encodes `MSA_READY` (0x002E) request.
    pub fn build_msa_ready(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        if self.stage != Stage::WaitMsaReady || self.pending_txn != 0 { return Err(Error::InvalidState); }
        let txn = self.txns.next();
        let w = TlvWriter::new(out, MsgType::Request, txn, MSG_MSA_READY)?;
        let len = w.finish()?;
        self.pending_txn = txn;
        self.stage = Stage::WaitMsaReady;
        Ok(len)
    }

    /// Step 4: encodes `CAP` (0x0024) request.
    pub fn build_cap(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        if self.stage != Stage::WaitCap || self.pending_txn != 0 { return Err(Error::InvalidState); }
        let txn = self.txns.next();
        let w = TlvWriter::new(out, MsgType::Request, txn, MSG_CAP)?;
        let len = w.finish()?;
        self.pending_txn = txn;
        self.stage = Stage::WaitCap;
        Ok(len)
    }

    /// Step 5: encodes the next `BDF_DOWNLOAD` (0x0025) segment (at most `MAX_BDF_CHUNK` bytes) from `bdf`.
    pub fn build_bdf_segment(&mut self, bdf: &[u8], out: &mut [u8]) -> Result<usize, Error> {
        if self.pending_txn != 0 || bdf.is_empty() || bdf.len() > u32::MAX as usize { return Err(Error::InvalidState); }
        let (offset, seg_id) = match self.stage {
            Stage::NeedBdf => (0usize, 0u32),
            Stage::WaitBdfSegment { next_offset, seg_id, total_size } if total_size == bdf.len() && next_offset < total_size => (next_offset, seg_id),
            _ => return Err(Error::InvalidState),
        };
        let remain = bdf.len().saturating_sub(offset);
        let take = remain.min(MAX_BDF_CHUNK);
        let is_end = offset + take >= bdf.len();

        let txn = self.txns.next();
        let mut w = TlvWriter::new(out, MsgType::Request, txn, MSG_BDF_DOWNLOAD)?;
        w.bool(0x01, true)?; // valid
        w.u32(0x10, self.cap.board_id)?; // file_id
        w.u32(0x11, bdf.len() as u32)?; // total_size
        w.u32(0x12, seg_id)?; // seg_id
        w.write_tlv(0x13, |sub| {
            sub.u16(take as u16)?;
            sub.bytes(&bdf[offset..offset + take])
        })?;
        w.bool(0x14, is_end)?; // end
        w.u8(0x15, 0)?; // bdf_type = 0 (bin, QMI_UNSIGNED_1_BYTE)
        let len = w.finish()?;
        self.pending_txn = txn;
        self.stage = Stage::WaitBdfSegment {
            next_offset: offset + take,
            seg_id: seg_id + 1,
            total_size: bdf.len(),
        };
        Ok(len)
    }

    pub fn build_cal_report(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        if self.stage != Stage::NeedCalReport { return Err(Error::InvalidState); }
        let txn = self.txns.next();
        let mut w = TlvWriter::new(out, MsgType::Request, txn, MSG_CAL_REPORT)?;
        w.u8(0x01, 0)?; // No saved calibration IDs on the JR510.
        let len = w.finish()?;
        self.pending_txn = txn;
        self.stage = Stage::WaitCalReport;
        Ok(len)
    }

    fn check_result(r: &TlvReader<'_>, mid: u16) -> Result<(), Error> {
        let mut results = r.iter().filter(|(tag, _)| *tag == qmi::TLV_RESULT);
        let (_, raw) = results.next().ok_or(Error::MissingResult)?;
        if raw.len() != 4 || results.next().is_some() {
            return Err(qmi::Error::MalformedTlv.into());
        }
        let res = QmiResult::decode(raw)?;
        if !res.is_ok() {
            return Err(Error::QmiFailure(mid, res.error));
        }
        Ok(())
    }

    /// DMS has a separate QRTR endpoint and a single transaction per modem boot.
    pub fn needs_dms(&self) -> bool {
        self.stage == Stage::WaitFwReady && self.fw_ready_seen && self.pending_txn == 0
    }

    pub fn build_dms_request(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        if !self.needs_dms() { return Err(Error::InvalidState); }
        let mut w = TlvWriter::new(out, MsgType::Request, 1, MSG_DMS_GET_MAC)?;
        w.u32(1, 0)?; // WLAN only.
        let n = w.finish()?;
        self.stage = Stage::WaitDms;
        Ok(n)
    }

    pub fn on_dms_rx(&mut self, msg: &[u8]) -> Result<(), Error> {
        if self.stage != Stage::WaitDms { return self.fail(Error::InvalidState); }
        match Self::parse_dms_mac(msg) {
            Ok(addr) => {
                self.mac = Some(addr);
                self.stage = Stage::NeedMac;
                Ok(())
            }
            Err(e) => self.fail(e),
        }
    }

    fn parse_dms_mac(msg: &[u8]) -> Result<[u8; 6], Error> {
        let (h, r) = TlvReader::parse(msg)?;
        if h.msg_type != MsgType::Response || h.msg_id != MSG_DMS_GET_MAC ||
            h.txn_id != 1 || qmi::HEADER_SIZE + h.len as usize != msg.len() {
            return Err(Error::UnexpectedMsg(h.msg_id));
        }
        Self::check_result(&r, h.msg_id)?;
        let mut addresses = r.iter().filter(|(tag, _)| *tag == 0x10);
        let (_, raw) = addresses.next().ok_or(Error::InvalidAddress)?;
        if raw.len() != 7 || raw[0] != 6 || raw[1] & 1 != 0 || raw[1..] == [0; 6] ||
            addresses.next().is_some() {
            return Err(Error::InvalidAddress);
        }
        raw[1..].try_into().map_err(|_| Error::InvalidAddress)
    }

    fn build_mac_request(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        let mac = self.mac.ok_or(Error::InvalidAddress)?;
        let txn = self.txns.next();
        let mut w = TlvWriter::new(out, MsgType::Request, txn, MSG_MAC_ADDR)?;
        w.bytes(0x10, &mac)?;
        let n = w.finish()?;
        self.pending_txn = txn;
        self.stage = Stage::WaitMac;
        Ok(n)
    }

    pub fn mission_address(&self) -> Option<[u8; 6]> {
        if self.stage == Stage::MissionReady { self.mac } else { None }
    }

    /// Step 7: encodes `WLAN_CFG` (0x0023) with copy-engine pipes and service mappings.
    pub fn build_wlan_cfg(
        &mut self,
        host_version: &str,
        pipes: &[CePipeCfg],
        svc_map: &[SvcPipeMap],
        out: &mut [u8],
    ) -> Result<usize, Error> {
        if self.stage != Stage::NeedCfg || !self.fw_ready_seen || self.pending_txn != 0 { return Err(Error::InvalidState); }
        let txn = self.txns.next();
        let mut w = TlvWriter::new(out, MsgType::Request, txn, MSG_WLAN_CFG)?;
        if host_version.len() > 16 || pipes.len() > 12 || svc_map.len() > 24 { return Err(Error::InvalidState); }
        w.str(0x10, host_version)?;
        w.write_tlv(0x11, |sub| {
            sub.u8(pipes.len() as u8)?;
            for p in pipes {
                sub.u32(p.pipe_num)?;
                sub.u32(p.pipe_dir)?;
                sub.u32(p.nentries)?;
                sub.u32(p.nbytes_max)?;
                sub.u32(p.flags)?;
            }
            Ok(())
        })?;
        w.write_tlv(0x12, |sub| {
            sub.u8(svc_map.len() as u8)?;
            for s in svc_map {
                sub.u32(s.service_id)?;
                sub.u32(s.pipe_dir)?;
                sub.u32(s.pipe_num)?;
            }
            Ok(())
        })?;
        w.write_tlv(0x13, |sub| {
            let shadow = crate::ce::WCN3990_SHADOW;
            sub.u8(shadow.len() as u8)?;
            for &(pipe, offset) in shadow {
                sub.u16(pipe)?;
                sub.u16(offset)?;
            }
            Ok(())
        })?;
        let len = w.finish()?;
        self.pending_txn = txn;
        self.stage = Stage::WaitWlanCfg;
        Ok(len)
    }

    /// Step 8: encodes `WLAN_MODE` (0x0022) (e.g. `MODE_MISSION = 0`).
    pub fn build_wlan_mode(&mut self, mode: u32, out: &mut [u8]) -> Result<usize, Error> {
        if self.stage != Stage::WaitWlanMode || self.pending_txn != 0 { return Err(Error::InvalidState); }
        let txn = self.txns.next();
        let mut w = TlvWriter::new(out, MsgType::Request, txn, MSG_WLAN_MODE)?;
        w.u32(0x01, mode)?;
        w.bool(0x10, false)?; // hw_debug
        let len = w.finish()?;
        self.pending_txn = txn;
        self.stage = Stage::WaitWlanMode;
        Ok(len)
    }

    /// Only a matching response can release the next request.
    pub fn next_request(&mut self, bdf: &[u8], out: &mut [u8]) -> Result<Option<usize>, Error> {
        if self.pending_txn != 0 { return Ok(None); }
        let n = match self.stage {
            Stage::Init => self.build_ind_register(out)?,
            Stage::WaitMsaInfo => self.build_msa_info(out)?,
            Stage::WaitMsaReady => self.build_msa_ready(out)?,
            Stage::WaitCap => self.build_cap(out)?,
            Stage::NeedBdf | Stage::WaitBdfSegment { .. } => self.build_bdf_segment(bdf, out)?,
            Stage::NeedCalReport => self.build_cal_report(out)?,
            Stage::NeedMac => self.build_mac_request(out)?,
            Stage::NeedCfg => self.build_wlan_cfg(
                "MIND-WCN3990", crate::ce::WCN3990_PIPES, crate::ce::WCN3990_SVC_MAP, out)?,
            Stage::WaitWlanMode => self.build_wlan_mode(MODE_MISSION, out)?,
            _ => return Ok(None),
        };
        Ok(Some(n))
    }

    /// Processes an incoming QMI message (Response or Indication) from WLFW (`0x45`).
    /// Advances `self.stage`; on error sets `self.stage = Stage::Failed(err)` and returns `Err(err)`.
    pub fn on_rx(&mut self, msg: &[u8]) -> Result<Stage, Error> {
        if let Stage::Failed(err) = self.stage { return Err(err); }
        let result = self.receive(msg);
        if let Err(err) = result { self.stage = Stage::Failed(err); }
        result
    }

    fn receive(&mut self, msg: &[u8]) -> Result<Stage, Error> {
        let (hdr, r) = TlvReader::parse(msg)?;
        if qmi::HEADER_SIZE + hdr.len as usize != msg.len() {
            return Err(qmi::Error::MalformedTlv.into());
        }
        if hdr.msg_type == MsgType::Indication {
            if hdr.msg_id == MSG_FW_READY_IND && hdr.len != 0 {
                return Err(qmi::Error::MalformedTlv.into());
            }
            match hdr.msg_id {
                MSG_FW_READY_IND if matches!(self.stage, Stage::WaitCalReport | Stage::WaitFwReady) => self.fw_ready_seen = true,
                MSG_MSA_READY_IND => { self.msa_ready_ind_seen = true; }
                MSG_FW_INIT_DONE_IND => { self.fw_init_done_seen = true; }
                MSG_PIN_CONNECT_RESULT_IND => self.pin_connect_result_seen = true,
                _ => {}
            }
            return Ok(self.stage);
        }
        if hdr.msg_type != MsgType::Response {
            return self.fail(Error::UnexpectedMsg(hdr.msg_id));
        }
        if self.pending_txn == 0 || hdr.txn_id != self.pending_txn {
            return self.fail(Error::TxnMismatch { expected: self.pending_txn, got: hdr.txn_id });
        }
        Self::check_result(&r, hdr.msg_id)?;
        self.pending_txn = 0;
        match (self.stage, hdr.msg_id) {
            (Stage::WaitIndRegister, MSG_IND_REGISTER) => {
                // Caller immediately issues MSA_INFO next.
                self.stage = Stage::WaitMsaInfo;
            }
            (Stage::WaitMsaInfo, MSG_MSA_INFO) => {
                self.parse_msa_regions(&r)?;
                self.stage = Stage::WaitMsaReady;
            }
            (Stage::WaitMsaReady, MSG_MSA_READY) => {
                self.stage = Stage::WaitCap;
            }
            (Stage::WaitCap, MSG_CAP) => {
                self.parse_cap(&r)?;
                self.stage = Stage::NeedBdf;
            }
            (Stage::WaitBdfSegment { next_offset, total_size, .. }, MSG_BDF_DOWNLOAD) => {
                if next_offset >= total_size {
                    self.stage = Stage::NeedCalReport;
                }
            }
            (Stage::WaitCalReport, MSG_CAL_REPORT) => self.stage = Stage::WaitFwReady,
            (Stage::WaitMac, MSG_MAC_ADDR) => self.stage = Stage::NeedCfg,
            (Stage::WaitWlanCfg, MSG_WLAN_CFG) => {
                self.stage = Stage::WaitWlanMode;
            }
            (Stage::WaitWlanMode, MSG_WLAN_MODE) => {
                self.stage = Stage::MissionReady;
            }
            (_, other) => return self.fail(Error::UnexpectedMsg(other)),
        }
        Ok(self.stage)
    }

    fn parse_msa_regions(&mut self, r: &TlvReader<'_>) -> Result<(), Error> {
        self.msa_regions = [None; MAX_MSA_REGIONS];
        self.msa_region_count = 0;
        // WCN3990 returns mem_region_info in mandatory TLV 0x03 (verified live in mob41-w5l-wlfw).
        let raw = r.find(0x03).ok_or(qmi::Error::MalformedTlv)?;
        let mut sub = SubReader::new(raw);
        let count = sub.u8()? as usize;
        if !(1..=MAX_MSA_REGIONS).contains(&count) || raw.len() != 1 + 13 * count {
            return Err(qmi::Error::MalformedTlv.into());
        }
        let msa_end = self.msa_base.checked_add(self.msa_size as u64).ok_or(Error::InvalidState)?;
        for i in 0..count {
            let addr = sub.u64()?;
            let size = sub.u32()?;
            let secure_flag = sub.u8()?;
            let end = addr.checked_add(size as u64).ok_or(Error::MsaOutOfBounds { addr, size })?;
            if size == 0 || addr < self.msa_base || end > msa_end || secure_flag > 1 {
                return self.fail(Error::MsaOutOfBounds { addr, size });
            }
            self.msa_regions[i] = Some(MsaRegion { addr, size, secure_flag });
            self.msa_region_count = i + 1;
        }
        Ok(())
    }

    fn parse_cap(&mut self, r: &TlvReader<'_>) -> Result<(), Error> {
        let mut seen = 0u8;
        for (tag, raw) in r.iter() {
            let valid = match tag {
                0x10 => raw.len() == 8,
                0x11 | 0x12 => raw.len() == 4,
                0x13 => raw.len() >= 4,
                _ => continue,
            };
            let bit = 1 << (tag - 0x10);
            if !valid || seen & bit != 0 { return Err(qmi::Error::MalformedTlv.into()); }
            seen |= bit;
        }
        if let Some(raw) = r.find(0x10) {
            let mut s = SubReader::new(raw);
            if let (Ok(id), Ok(fam)) = (s.u32(), s.u32()) {
                self.cap.chip_id = id;
                self.cap.chip_family = fam;
            }
        }
        if let Some(raw) = r.find(0x11) {
            let mut s = SubReader::new(raw);
            if let Ok(bid) = s.u32() { self.cap.board_id = bid; }
        }
        if let Some(raw) = r.find(0x12) {
            let mut s = SubReader::new(raw);
            if let Ok(sid) = s.u32() { self.cap.soc_id = sid; }
        }
        if let Some(raw) = r.find(0x13) {
            let mut s = SubReader::new(raw);
            if let Ok(ver) = s.u32() {
                self.cap.fw_version = ver;
                let rest = s.rest();
                let n = rest.len().min(self.cap.fw_build_timestamp.len());
                self.cap.fw_build_timestamp[..n].copy_from_slice(&rest[..n]);
            }
        }
        if let Some(raw) = r.find(0x14) {
            let n = raw.len().min(self.cap.fw_build_id.len());
            self.cap.fw_build_id[..n].copy_from_slice(&raw[..n]);
        }
        Ok(())
    }

    fn fail<T>(&mut self, e: Error) -> Result<T, Error> {
        self.stage = Stage::Failed(e);
        Err(e)
    }
}

/// Helper to build a QMI response for host tests modelling WLFW.
pub fn encode_result_resp(txn_id: u16, msg_id: u16, res: QmiResult, out: &mut [u8]) -> Result<usize, qmi::Error> {
    let mut w = TlvWriter::new(out, MsgType::Response, txn_id, msg_id)?;
    w.result(res)?;
    w.finish()
}
