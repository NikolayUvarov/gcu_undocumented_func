//! Qualcomm QMI Remote File System (`rmtfs`, service 14 / `0x0E`, v1, i0) over RAM EFS images
//! with an explicit, logged write-back policy (100005-MOB-0047).
//!
//! Wire layout follows public `linux-msm/rmtfs` `qmi_rmtfs.qmi` (BSD-3-Clause, layouts/constants only).
//! Partition geometry matches the POCO C40 (JLQ JR510) GPT: `modemst1`, `modemst2`, `fsg` (3 MiB =
//! 6144 x 512 B sectors each) and `fsc` (128 KiB = 256 x 512 B sectors), with `qcom,rmtfs_sharedmem@0`
//! (3 MiB). Default policy is `RamOnly`: modem writes stay in RAM and never touch eMMC; `fsg` is
//! unconditionally read-only under every policy.
#![allow(dead_code)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use crate::qcom_ipc::qmi::{self, MsgType, QmiResult, SubReader, TlvReader, TlvWriter};
use crate::qcom_ipc::qrtr::encode_instance;

pub const SERVICE_ID: u32 = 14;
pub const INSTANCE_WORD: u32 = encode_instance(1, 0);
pub const DEFAULT_PORT: u32 = 0x0E;
pub const SECTOR_SIZE: usize = 512;

/// POCO C40 (JLQ JR510) EFS partition geometry (512-byte sectors) and shared-memory window.
pub const JR510_MODEMST_SECTORS: u32 = 6144; // 3,145,728 B (3 MiB)
pub const JR510_FSG_SECTORS: u32 = 6144;     // 3,145,728 B (3 MiB, always read-only)
pub const JR510_FSC_SECTORS: u32 = 256;      // 131,072 B (128 KiB)
pub const JR510_SHM_SIZE: usize = 3 * 1024 * 1024;

pub const MSG_OPEN: u16 = 0x0001;
pub const MSG_CLOSE: u16 = 0x0002;
pub const MSG_RW_IOVEC: u16 = 0x0003;
pub const MSG_ALLOC_BUFF: u16 = 0x0004;
pub const MSG_GET_DEV_ERROR: u16 = 0x0005;
pub const MSG_FORCE_SYNC_IND: u16 = 0x0006;

pub const ERR_NONE: u16 = 0;
pub const ERR_INTERNAL: u16 = 1;
pub const ERR_MALFORMED_MSG: u16 = 2;

pub const MAX_CALLERS: usize = 10;
pub const MAX_AUDIT_LOG: usize = 64;

/// Explicit EFS persistence policy enforced by `RmtfsServer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteBackPolicy {
    /// Modem writes update only the in-RAM image and are discarded on reboot (default).
    RamOnly,
    /// Writes stay in RAM until an explicit privileged `sync_partition` flushes them with a SHA-256 audit log.
    ExplicitLoggedSync,
}

/// Optional persistent storage sink used only under `WriteBackPolicy::ExplicitLoggedSync`.
pub trait SyncSink {
    fn write_partition(&mut self, name: &str, data: &[u8], sha256_hex: &str) -> Result<(), &'static str>;
}

/// One in-RAM EFS partition image served to the modem via `rmtfs`.
pub struct PartitionImage {
    pub qmi_path: &'static str,
    pub name: &'static str,
    pub read_only: bool,
    pub data: Vec<u8>,
    pub dirty: bool,
    pub reads: u32,
    pub writes: u32,
    pub syncs: u32,
}

impl PartitionImage {
    pub fn new(qmi_path: &'static str, name: &'static str, read_only: bool, mut data: Vec<u8>) -> Self {
        let rem = data.len() % SECTOR_SIZE;
        if rem != 0 {
            data.resize(data.len() + (SECTOR_SIZE - rem), 0);
        }
        Self { qmi_path, name, read_only, data, dirty: false, reads: 0, writes: 0, syncs: 0 }
    }

    pub fn sectors(&self) -> u32 {
        (self.data.len() / SECTOR_SIZE) as u32
    }
}

/// Read-only snapshot of one partition's accounting for `idl/telephony.wit`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartitionStats {
    pub name: &'static str,
    pub sectors: u32,
    pub read_only: bool,
    pub dirty: bool,
    pub reads: u32,
    pub writes: u32,
    pub syncs: u32,
}

#[derive(Clone, Copy, Debug)]
struct Caller {
    id: u32,
    peer_node: u32,
    part_idx: usize,
    dev_error: u8,
}

/// One scatter-gather sector transfer inside `MSG_RW_IOVEC`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IovecEntry {
    pub sector_addr: u32,
    pub phys_offset: u32,
    pub num_sector: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncError {
    PolicyRamOnly,
    ReadOnlyPartition,
    NotFound,
    NotDirty,
    SinkFailed(&'static str),
}

/// QMI `rmtfs` server holding RAM EFS partition images, the shared DMA buffer, and audit logs.
pub struct RmtfsServer {
    policy: WriteBackPolicy,
    shm_phys_base: u64,
    shm: Vec<u8>,
    partitions: Vec<PartitionImage>,
    callers: [Option<Caller>; MAX_CALLERS],
    next_caller_id: u32,
    audit: Vec<String>,
    force_sync_requested: Vec<u32>,
}

impl RmtfsServer {
    pub fn new(
        policy: WriteBackPolicy,
        shm_phys_base: u64,
        shm_size: usize,
        partitions: Vec<PartitionImage>,
    ) -> Self {
        Self {
            policy,
            shm_phys_base,
            shm: vec![0u8; shm_size],
            partitions,
            callers: [None; MAX_CALLERS],
            next_caller_id: 1,
            audit: Vec::new(),
            force_sync_requested: Vec::new(),
        }
    }

    /// Creates a server pre-populated with zeroed synthetic images matching the POCO C40 GPT layout.
    pub fn jr510_blank(policy: WriteBackPolicy, shm_phys_base: u64) -> Self {
        let parts = vec![
            PartitionImage::new("/boot/modem_fs1", "modemst1", false, vec![0u8; JR510_MODEMST_SECTORS as usize * SECTOR_SIZE]),
            PartitionImage::new("/boot/modem_fs2", "modemst2", false, vec![0u8; JR510_MODEMST_SECTORS as usize * SECTOR_SIZE]),
            PartitionImage::new("/boot/modem_fsg", "fsg", true, vec![0u8; JR510_FSG_SECTORS as usize * SECTOR_SIZE]),
            PartitionImage::new("/boot/modem_fsc", "fsc", false, vec![0u8; JR510_FSC_SECTORS as usize * SECTOR_SIZE]),
        ];
        Self::new(policy, shm_phys_base, JR510_SHM_SIZE, parts)
    }

    pub fn policy(&self) -> WriteBackPolicy { self.policy }
    pub fn shm(&self) -> &[u8] { &self.shm }
    pub fn shm_mut(&mut self) -> &mut [u8] { &mut self.shm }
    pub fn shm_phys_base(&self) -> u64 { self.shm_phys_base }
    pub fn audit_log(&self) -> &[String] { &self.audit }
    pub fn force_sync_requests(&self) -> &[u32] { &self.force_sync_requested }

    pub fn partition_stats(&self) -> Vec<PartitionStats> {
        self.partitions
            .iter()
            .map(|p| PartitionStats {
                name: p.name,
                sectors: p.sectors(),
                read_only: p.read_only,
                dirty: p.dirty,
                reads: p.reads,
                writes: p.writes,
                syncs: p.syncs,
            })
            .collect()
    }

    pub fn partition_data(&self, name: &str) -> Option<&[u8]> {
        self.partitions.iter().find(|p| p.name == name).map(|p| p.data.as_slice())
    }

    fn log_audit(&mut self, line: String) {
        if self.audit.len() >= MAX_AUDIT_LOG {
            self.audit.remove(0);
        }
        self.audit.push(line);
    }

    /// Explicitly syncs one dirty partition to `sink` when `ExplicitLoggedSync` is active.
    pub fn sync_partition(
        &mut self,
        name: &str,
        sink: &mut dyn SyncSink,
    ) -> Result<String, SyncError> {
        if self.policy != WriteBackPolicy::ExplicitLoggedSync {
            self.log_audit(format!("[TELEPHONY] RMTFS SYNC REFUSED ({}): POLICY IS RAM-ONLY", name));
            return Err(SyncError::PolicyRamOnly);
        }
        let Some(idx) = self.partitions.iter().position(|p| p.name == name) else {
            return Err(SyncError::NotFound);
        };
        if self.partitions[idx].read_only || self.partitions[idx].name == "fsg" {
            self.log_audit(format!("[TELEPHONY] RMTFS SYNC REFUSED ({}): PARTITION IS ALWAYS READ-ONLY", name));
            return Err(SyncError::ReadOnlyPartition);
        }
        if !self.partitions[idx].dirty {
            return Err(SyncError::NotDirty);
        }
        let digest = sha256_hex(&self.partitions[idx].data);
        let bytes = self.partitions[idx].data.len();
        self.log_audit(format!(
            "[TELEPHONY] RMTFS SYNC START: part={} bytes={} sha256={}",
            name, bytes, digest
        ));
        if let Err(reason) = sink.write_partition(name, &self.partitions[idx].data, &digest) {
            self.log_audit(format!("[TELEPHONY] RMTFS SYNC FAILED: part={} reason={}", name, reason));
            return Err(SyncError::SinkFailed(reason));
        }
        self.partitions[idx].dirty = false;
        self.partitions[idx].syncs = self.partitions[idx].syncs.saturating_add(1);
        self.log_audit(format!(
            "[TELEPHONY] RMTFS SYNC DONE: part={} syncs={} sha256={}",
            name, self.partitions[idx].syncs, digest
        ));
        Ok(digest)
    }

    /// Encodes a `MSG_FORCE_SYNC_IND` (0x0006) indication listing `caller_ids`.
    pub fn encode_force_sync_ind(txn_id: u16, caller_ids: &[u32], out: &mut [u8]) -> Result<usize, qmi::Error> {
        let count = caller_ids.len().min(MAX_CALLERS);
        let mut w = TlvWriter::new(out, MsgType::Indication, txn_id, MSG_FORCE_SYNC_IND)?;
        w.write_tlv(0x01, |sub| {
            sub.u8(count as u8)?;
            for &id in &caller_ids[..count] {
                sub.u32(id)?;
            }
            Ok(())
        })?;
        w.finish()
    }

    /// Handles one incoming QMI `rmtfs` request from `peer_node` and encodes the QMI response into `out`.
    pub fn handle(&mut self, peer_node: u32, req: &[u8], out: &mut [u8]) -> Result<usize, qmi::Error> {
        let (hdr, reader) = TlvReader::parse(req)?;
        if hdr.msg_type != MsgType::Request {
            let mut w = TlvWriter::new(out, MsgType::Response, hdr.txn_id, hdr.msg_id)?;
            w.result(QmiResult::failure(ERR_MALFORMED_MSG))?;
            return w.finish();
        }
        match hdr.msg_id {
            MSG_OPEN => self.handle_open(peer_node, hdr.txn_id, &reader, out),
            MSG_CLOSE => self.handle_close(peer_node, hdr.txn_id, &reader, out),
            MSG_ALLOC_BUFF => self.handle_alloc_buff(peer_node, hdr.txn_id, &reader, out),
            MSG_RW_IOVEC => self.handle_rw_iovec(peer_node, hdr.txn_id, &reader, out),
            MSG_GET_DEV_ERROR => self.handle_get_dev_error(peer_node, hdr.txn_id, &reader, out),
            _ => {
                let mut w = TlvWriter::new(out, MsgType::Response, hdr.txn_id, hdr.msg_id)?;
                w.result(QmiResult::failure(ERR_MALFORMED_MSG))?;
                w.finish()
            }
        }
    }

    fn find_caller_mut(&mut self, peer_node: u32, caller_id: u32) -> Option<&mut Caller> {
        self.callers
            .iter_mut()
            .flatten()
            .find(|c| c.id == caller_id && c.peer_node == peer_node)
    }

    fn handle_open(
        &mut self,
        peer_node: u32,
        txn_id: u16,
        reader: &TlvReader<'_>,
        out: &mut [u8],
    ) -> Result<usize, qmi::Error> {
        let mut w = TlvWriter::new(out, MsgType::Response, txn_id, MSG_OPEN)?;
        let Some(path) = reader.find_str(0x01) else {
            w.result(QmiResult::failure(ERR_MALFORMED_MSG))?;
            return w.finish();
        };
        let Some(part_idx) = self.partitions.iter().position(|p| p.qmi_path == path) else {
            self.log_audit(format!("[TELEPHONY] RMTFS OPEN REFUSED: UNKNOWN PATH {}", path));
            w.result(QmiResult::failure(ERR_INTERNAL))?;
            return w.finish();
        };
        // Re-opening an already-open path from the same peer returns its existing caller ID.
        if let Some(existing) = self.callers.iter().flatten().find(|c| c.peer_node == peer_node && c.part_idx == part_idx) {
            let cid = existing.id;
            w.result(QmiResult::SUCCESS)?;
            w.u32(0x10, cid)?;
            return w.finish();
        }
        let Some(slot) = self.callers.iter_mut().find(|c| c.is_none()) else {
            w.result(QmiResult::failure(ERR_INTERNAL))?;
            return w.finish();
        };
        let cid = self.next_caller_id;
        self.next_caller_id = self.next_caller_id.wrapping_add(1).max(1);
        *slot = Some(Caller { id: cid, peer_node, part_idx, dev_error: 0 });
        let pname = self.partitions[part_idx].name;
        self.log_audit(format!("[TELEPHONY] RMTFS OPEN: path={} part={} caller={}", path, pname, cid));
        w.result(QmiResult::SUCCESS)?;
        w.u32(0x10, cid)?;
        w.finish()
    }

    fn handle_close(
        &mut self,
        peer_node: u32,
        txn_id: u16,
        reader: &TlvReader<'_>,
        out: &mut [u8],
    ) -> Result<usize, qmi::Error> {
        let mut w = TlvWriter::new(out, MsgType::Response, txn_id, MSG_CLOSE)?;
        let Some(cid) = reader.find_u32(0x01) else {
            w.result(QmiResult::failure(ERR_MALFORMED_MSG))?;
            return w.finish();
        };
        let mut found = false;
        for slot in &mut self.callers {
            if slot.map_or(false, |c| c.id == cid && c.peer_node == peer_node) {
                *slot = None;
                found = true;
                break;
            }
        }
        if !found {
            w.result(QmiResult::failure(ERR_INTERNAL))?;
        } else {
            self.log_audit(format!("[TELEPHONY] RMTFS CLOSE: caller={}", cid));
            w.result(QmiResult::SUCCESS)?;
        }
        w.finish()
    }

    fn handle_alloc_buff(
        &mut self,
        peer_node: u32,
        txn_id: u16,
        reader: &TlvReader<'_>,
        out: &mut [u8],
    ) -> Result<usize, qmi::Error> {
        let mut w = TlvWriter::new(out, MsgType::Response, txn_id, MSG_ALLOC_BUFF)?;
        let (Some(cid), Some(size)) = (reader.find_u32(0x01), reader.find_u32(0x02)) else {
            w.result(QmiResult::failure(ERR_MALFORMED_MSG))?;
            return w.finish();
        };
        if self.find_caller_mut(peer_node, cid).is_none() {
            w.result(QmiResult::failure(ERR_INTERNAL))?;
            return w.finish();
        }
        if (size as usize) > self.shm.len() {
            self.log_audit(format!(
                "[TELEPHONY] RMTFS ALLOC_BUFF REFUSED: caller={} size={} > shm={}",
                cid, size, self.shm.len()
            ));
            w.result(QmiResult::failure(ERR_INTERNAL))?;
            return w.finish();
        }
        w.result(QmiResult::SUCCESS)?;
        w.u64(0x10, self.shm_phys_base)?;
        w.finish()
    }

    fn resolve_shm_offset(&self, raw_addr: u32) -> Option<usize> {
        let addr = raw_addr as u64;
        let shm_end = self.shm_phys_base.checked_add(self.shm.len() as u64)?;
        if self.shm_phys_base != 0 && addr >= self.shm_phys_base && addr < shm_end {
            // Absolute physical address inside the shared buffer (observed on POCO C40 JR510).
            Some((addr - self.shm_phys_base) as usize)
        } else if (raw_addr as usize) < self.shm.len() {
            // 0-based offset into the shared buffer.
            Some(raw_addr as usize)
        } else {
            None
        }
    }

    fn handle_rw_iovec(
        &mut self,
        peer_node: u32,
        txn_id: u16,
        reader: &TlvReader<'_>,
        out: &mut [u8],
    ) -> Result<usize, qmi::Error> {
        let mut w = TlvWriter::new(out, MsgType::Response, txn_id, MSG_RW_IOVEC)?;
        let (Some(cid), Some(dir), Some(iov_raw), Some(force_sync)) = (
            reader.find_u32(0x01),
            reader.find_u8(0x02),
            reader.find(0x03),
            reader.find_u8(0x04),
        ) else {
            w.result(QmiResult::failure(ERR_MALFORMED_MSG))?;
            return w.finish();
        };
        let is_write = match dir {
            0 => false,
            1 => true,
            _ => {
                w.result(QmiResult::failure(ERR_MALFORMED_MSG))?;
                return w.finish();
            }
        };
        let mut sr = SubReader::new(iov_raw);
        let Ok(count) = sr.u8() else {
            w.result(QmiResult::failure(ERR_MALFORMED_MSG))?;
            return w.finish();
        };
        let mut entries = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let (Ok(sector_addr), Ok(phys_offset), Ok(num_sector)) = (sr.u32(), sr.u32(), sr.u32()) else {
                w.result(QmiResult::failure(ERR_MALFORMED_MSG))?;
                return w.finish();
            };
            entries.push(IovecEntry { sector_addr, phys_offset, num_sector });
        }
        let Some(caller_idx) = self.callers.iter().position(|c| c.map_or(false, |c| c.id == cid && c.peer_node == peer_node)) else {
            w.result(QmiResult::failure(ERR_INTERNAL))?;
            return w.finish();
        };
        let part_idx = self.callers[caller_idx].unwrap().part_idx;
        let part_name = self.partitions[part_idx].name;
        let part_ro = self.partitions[part_idx].read_only;

        if is_write && (part_ro || part_name == "fsg") {
            if let Some(c) = self.callers[caller_idx].as_mut() {
                c.dev_error = 1;
            }
            self.log_audit(format!(
                "[TELEPHONY] RMTFS WRITE REFUSED: {} IS ALWAYS READ-ONLY (caller={})",
                part_name, cid
            ));
            w.result(QmiResult::failure(ERR_INTERNAL))?;
            return w.finish();
        }

        // Validate every iovec entry before copying any byte so a bad scatter-gather never half-writes.
        let part_len = self.partitions[part_idx].data.len();
        let shm_len = self.shm.len();
        let mut resolved = Vec::with_capacity(entries.len());
        let mut total_sectors = 0u32;
        for e in &entries {
            let Some(byte_len) = (e.num_sector as usize).checked_mul(SECTOR_SIZE) else {
                w.result(QmiResult::failure(ERR_INTERNAL))?;
                return w.finish();
            };
            let Some(part_off) = (e.sector_addr as usize).checked_mul(SECTOR_SIZE) else {
                w.result(QmiResult::failure(ERR_INTERNAL))?;
                return w.finish();
            };
            let Some(part_end) = part_off.checked_add(byte_len) else {
                w.result(QmiResult::failure(ERR_INTERNAL))?;
                return w.finish();
            };
            let Some(shm_off) = self.resolve_shm_offset(e.phys_offset) else {
                if let Some(c) = self.callers[caller_idx].as_mut() {
                    c.dev_error = 2;
                }
                self.log_audit(format!(
                    "[TELEPHONY] RMTFS IOVEC BAD SHM ADDR: part={} sec={} n={} addr={:#x}",
                    part_name, e.sector_addr, e.num_sector, e.phys_offset
                ));
                w.result(QmiResult::failure(ERR_INTERNAL))?;
                return w.finish();
            };
            let Some(shm_end) = shm_off.checked_add(byte_len) else {
                w.result(QmiResult::failure(ERR_INTERNAL))?;
                return w.finish();
            };
            if part_end > part_len || shm_end > shm_len {
                if let Some(c) = self.callers[caller_idx].as_mut() {
                    c.dev_error = 2;
                }
                self.log_audit(format!(
                    "[TELEPHONY] RMTFS IOVEC OUT OF BOUNDS: part={} sec={} n={} shm_off={:#x}",
                    part_name, e.sector_addr, e.num_sector, shm_off
                ));
                w.result(QmiResult::failure(ERR_INTERNAL))?;
                return w.finish();
            }
            resolved.push((part_off, shm_off, byte_len));
            total_sectors = total_sectors.saturating_add(e.num_sector);
        }

        for (part_off, shm_off, byte_len) in resolved {
            if is_write {
                self.partitions[part_idx].data[part_off..part_off + byte_len]
                    .copy_from_slice(&self.shm[shm_off..shm_off + byte_len]);
            } else {
                self.shm[shm_off..shm_off + byte_len]
                    .copy_from_slice(&self.partitions[part_idx].data[part_off..part_off + byte_len]);
            }
        }
        if let Some(c) = self.callers[caller_idx].as_mut() {
            c.dev_error = 0;
        }
        if is_write {
            self.partitions[part_idx].dirty = true;
            self.partitions[part_idx].writes = self.partitions[part_idx].writes.saturating_add(1);
            let mode = match self.policy {
                WriteBackPolicy::RamOnly => "RAM-ONLY",
                WriteBackPolicy::ExplicitLoggedSync => "RAM-STAGED",
            };
            self.log_audit(format!(
                "[TELEPHONY] RMTFS WRITE ({}): part={} sectors={} force_sync={}",
                mode, part_name, total_sectors, force_sync
            ));
            if force_sync != 0 {
                self.force_sync_requested.push(cid);
            }
        } else {
            self.partitions[part_idx].reads = self.partitions[part_idx].reads.saturating_add(1);
        }
        w.result(QmiResult::SUCCESS)?;
        w.finish()
    }

    fn handle_get_dev_error(
        &mut self,
        peer_node: u32,
        txn_id: u16,
        reader: &TlvReader<'_>,
        out: &mut [u8],
    ) -> Result<usize, qmi::Error> {
        let mut w = TlvWriter::new(out, MsgType::Response, txn_id, MSG_GET_DEV_ERROR)?;
        let Some(cid) = reader.find_u32(0x01) else {
            w.result(QmiResult::failure(ERR_MALFORMED_MSG))?;
            return w.finish();
        };
        let Some(caller) = self.find_caller_mut(peer_node, cid) else {
            w.result(QmiResult::failure(ERR_INTERNAL))?;
            return w.finish();
        };
        let err = caller.dev_error;
        w.result(QmiResult::SUCCESS)?;
        w.u8(0x10, err)?;
        w.finish()
    }
}

/// Self-contained FIPS 180-4 SHA-256 returning lowercase 64-char hex for EFS sync audit logs.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut block = [0u8; 64];
    let mut offset = 0usize;
    let mut compress = |blk: &[u8; 64]| {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([blk[i * 4], blk[i * 4 + 1], blk[i * 4 + 2], blk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    };
    while offset + 64 <= data.len() {
        block.copy_from_slice(&data[offset..offset + 64]);
        compress(&block);
        offset += 64;
    }
    let rem = data.len() - offset;
    block = [0u8; 64];
    block[..rem].copy_from_slice(&data[offset..]);
    block[rem] = 0x80;
    if rem >= 56 {
        compress(&block);
        block = [0u8; 64];
    }
    block[56..64].copy_from_slice(&bit_len.to_be_bytes());
    compress(&block);

    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for word in h {
        for byte in word.to_be_bytes() {
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0F) as usize] as char);
        }
    }
    out
}
