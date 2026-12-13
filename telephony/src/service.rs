//! Badge-enforced telephony service core bridging `idl/telephony.wit` 1.0 to QMI DMS/UIM/NAS/WMS,
//! `rmtfs` RAM EFS, and the 3GPP SMS PDU codec (100005-MOB-0047).
//! Zero syscalls here: directly tested in `tests/telephony_service_host.rs`.
#![allow(dead_code)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::dms::{self, OperatingMode};
use crate::nas::{self, Rat, RegState};
use crate::pdu::{self, MultipartAssembler};
use crate::qcom_ipc::qmi::TxnAlloc;
use crate::rmtfs::{PartitionStats, RmtfsServer, SyncError, SyncSink, WriteBackPolicy};
use crate::uim::{self, SimState};
use crate::wms::{self, EventReport};

/// IPC capability badge bits matching `idl/telephony.wit`.
pub const BADGE_READ: u64 = 1 << 0;
pub const BADGE_SMS_SEND: u64 = 1 << 1;
pub const BADGE_SIM_PIN: u64 = 1 << 2;
pub const BADGE_EFS_SYNC: u64 = 1 << 3;

pub const MAX_STORED_SMS: usize = 64;
pub const MAX_AUDIT_LOG: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceError {
    NoModem,
    Denied,
    Busy,
    Invalid,
    PinRequired,
    PinIncorrect,
    PinBlocked,
    NotRegistered,
    NotFound,
    Failed,
    Unsupported,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModemStatus {
    pub mode: OperatingMode,
    pub sim: SimState,
    pub pin_retries: u8,
    pub reg: RegState,
    pub rat: Rat,
    pub rssi_neg_dbm: u8,
    pub operator: String,
    pub imei: String,
    pub revision: String,
    pub smsc: String,
    /// Always `false` (MC-12.3: emergency calls are not guaranteed).
    pub emergency_calls_supported: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredSms {
    pub id: u32,
    pub incoming: bool,
    pub peer: String,
    pub timestamp: String,
    pub parts: u8,
    pub complete: bool,
    pub unread: bool,
    pub body: String,
}

/// Abstract QMI request/response exchange over QRTR to the modem.
pub trait QmiTransport {
    /// Sends one encoded QMI request to `service_id` and returns the raw QMI response bytes.
    fn transact(&mut self, service_id: u32, qmi_req: &[u8]) -> Result<Vec<u8>, ServiceError>;
}

/// Transport stub used when no modem QRTR link is attached yet.
pub struct AbsentTransport;

impl QmiTransport for AbsentTransport {
    fn transact(&mut self, _service_id: u32, _qmi_req: &[u8]) -> Result<Vec<u8>, ServiceError> {
        Err(ServiceError::NoModem)
    }
}

/// Complete state of the telephony service: `rmtfs` server, QMI clients, SMS store, and audit log.
pub struct TelephonyCore<T: QmiTransport> {
    pub transport: T,
    pub rmtfs: RmtfsServer,
    txns: TxnAlloc,
    sms_ref: u8,
    concat_ref: u8,
    next_sms_id: u32,
    messages: Vec<StoredSms>,
    assembler: MultipartAssembler,
    audit: Vec<String>,
    cached_smsc: String,
}

impl<T: QmiTransport> TelephonyCore<T> {
    pub fn new(transport: T, rmtfs: RmtfsServer) -> Self {
        Self {
            transport,
            rmtfs,
            txns: TxnAlloc::new(),
            sms_ref: 1,
            concat_ref: 1,
            next_sms_id: 1,
            messages: Vec::new(),
            assembler: MultipartAssembler::new(16),
            audit: Vec::new(),
            cached_smsc: String::new(),
        }
    }

    pub fn audit_log(&self) -> &[String] { &self.audit }

    fn log(&mut self, line: String) {
        if self.audit.len() >= MAX_AUDIT_LOG {
            self.audit.remove(0);
        }
        self.audit.push(line);
    }

    fn require(&mut self, badge: u64, needed: u64, pid: usize, op: &str) -> Result<(), ServiceError> {
        if (badge & needed) == needed && needed != 0 {
            Ok(())
        } else {
            self.log(format!(
                "[TELEPHONY] {} REFUSED TO PID {} (BADGE {:#x}): MISSING AUTHORITY (MC-3.1)",
                op, pid, badge
            ));
            Err(ServiceError::Denied)
        }
    }

    pub fn can_mint_reader(&mut self, badge: u64, pid: usize) -> Result<(), ServiceError> {
        self.require(badge, BADGE_READ, pid, "READER")
    }

    /// Queries combined DMS + UIM + NAS + WMS SMSC status.
    pub fn status(&mut self, badge: u64, pid: usize) -> Result<ModemStatus, ServiceError> {
        self.require(badge, BADGE_READ, pid, "STATUS")?;
        let mut buf = [0u8; 256];

        let n = dms::encode_get_operating_mode(self.txns.next(), &mut buf).map_err(|_| ServiceError::Failed)?;
        let resp = self.transport.transact(dms::SERVICE_ID, &buf[..n])?;
        let mode = dms::decode_get_operating_mode(&resp).map_err(|_| ServiceError::Failed)?;

        let n = dms::encode_get_rev_id(self.txns.next(), &mut buf).map_err(|_| ServiceError::Failed)?;
        let revision = match self.transport.transact(dms::SERVICE_ID, &buf[..n]) {
            Ok(r) => dms::decode_get_rev_id(&r).unwrap_or_default(),
            Err(_) => String::new(),
        };

        let n = dms::encode_get_ids(self.txns.next(), &mut buf).map_err(|_| ServiceError::Failed)?;
        let imei = match self.transport.transact(dms::SERVICE_ID, &buf[..n]) {
            Ok(r) => dms::decode_get_ids(&r).map(|d| d.imei).unwrap_or_default(),
            Err(_) => String::new(),
        };

        let n = uim::encode_get_card_status(self.txns.next(), &mut buf).map_err(|_| ServiceError::Failed)?;
        let (sim, pin_retries) = match self.transport.transact(uim::SERVICE_ID, &buf[..n]) {
            Ok(r) => uim::decode_get_card_status(&r).map(|c| c.primary_summary()).unwrap_or((SimState::Unknown, 0)),
            Err(_) => (SimState::Unknown, 0),
        };

        let n = nas::encode_get_serving_system(self.txns.next(), &mut buf).map_err(|_| ServiceError::Failed)?;
        let (reg, rat, operator) = match self.transport.transact(nas::SERVICE_ID, &buf[..n]) {
            Ok(r) => match nas::decode_get_serving_system(&r) {
                Ok(ss) => (ss.reg_state, ss.rat, ss.operator),
                Err(_) => (RegState::Unknown, Rat::None, String::new()),
            },
            Err(_) => (RegState::Unknown, Rat::None, String::new()),
        };

        let n = nas::encode_get_signal_strength(self.txns.next(), &mut buf).map_err(|_| ServiceError::Failed)?;
        let rssi_neg_dbm = match self.transport.transact(nas::SERVICE_ID, &buf[..n]) {
            Ok(r) => nas::decode_get_signal_strength(&r).map(|s| s.rssi_neg_dbm).unwrap_or(0),
            Err(_) => 0,
        };

        let n = wms::encode_get_smsc_address(self.txns.next(), &mut buf).map_err(|_| ServiceError::Failed)?;
        if let Ok(r) = self.transport.transact(wms::SERVICE_ID, &buf[..n]) {
            if let Ok(s) = wms::decode_get_smsc_address(&r) {
                self.cached_smsc = s;
            }
        }

        Ok(ModemStatus {
            mode,
            sim,
            pin_retries,
            reg,
            rat,
            rssi_neg_dbm,
            operator,
            imei,
            revision,
            smsc: self.cached_smsc.clone(),
            emergency_calls_supported: false,
        })
    }

    pub fn set_radio(&mut self, badge: u64, pid: usize, online: bool) -> Result<OperatingMode, ServiceError> {
        self.require(badge, BADGE_SIM_PIN, pid, "SET_RADIO")?;
        let target = if online { OperatingMode::Online } else { OperatingMode::LowPower };
        let mut buf = [0u8; 128];
        let n = dms::encode_set_operating_mode(self.txns.next(), target, &mut buf).map_err(|_| ServiceError::Failed)?;
        let resp = self.transport.transact(dms::SERVICE_ID, &buf[..n])?;
        dms::decode_set_operating_mode(&resp).map_err(|_| ServiceError::Failed)?;
        self.log(format!(
            "[TELEPHONY] RADIO MODE SET TO {:?} BY PID {} (BADGE {:#x})",
            target, pid, badge
        ));
        Ok(target)
    }

    pub fn unlock_pin(&mut self, badge: u64, pid: usize, pin: &str) -> Result<SimState, ServiceError> {
        self.require(badge, BADGE_SIM_PIN, pid, "UNLOCK_PIN")?;
        let mut buf = [0u8; 128];
        let n = uim::encode_verify_pin(self.txns.next(), pin, &mut buf).map_err(|_| ServiceError::Invalid)?;
        let resp = self.transport.transact(uim::SERVICE_ID, &buf[..n])?;
        let outcome = uim::decode_verify_pin(&resp).map_err(|_| ServiceError::Failed)?;
        // Never log the PIN value itself.
        if !outcome.verified {
            self.log(format!(
                "[TELEPHONY] SIM PIN REJECTED FOR PID {} (RETRIES LEFT: {:?})",
                pid, outcome.verify_retries_left
            ));
            return Err(if outcome.verify_retries_left == Some(0) {
                ServiceError::PinBlocked
            } else {
                ServiceError::PinIncorrect
            });
        }
        self.log(format!("[TELEPHONY] SIM PIN VERIFIED BY PID {} (BADGE {:#x})", pid, badge));
        let n = uim::encode_get_card_status(self.txns.next(), &mut buf).map_err(|_| ServiceError::Failed)?;
        let resp = self.transport.transact(uim::SERVICE_ID, &buf[..n])?;
        let (state, _) = uim::decode_get_card_status(&resp)
            .map(|c| c.primary_summary())
            .unwrap_or((SimState::Ready, 3));
        Ok(state)
    }

    pub fn send_sms(&mut self, badge: u64, pid: usize, to: &str, body: &str) -> Result<u32, ServiceError> {
        self.require(badge, BADGE_SMS_SEND, pid, "SEND_SMS")?;
        if to.is_empty() || body.is_empty() || to.len() > 24 || body.len() > 1024 {
            return Err(ServiceError::Invalid);
        }
        let smsc = (!self.cached_smsc.is_empty()).then_some(self.cached_smsc.as_str());
        let pdus = pdu::encode_submit(to, body, self.sms_ref, self.concat_ref, smsc)
            .map_err(|_| ServiceError::Invalid)?;
        self.sms_ref = self.sms_ref.wrapping_add(pdus.len() as u8);
        self.concat_ref = self.concat_ref.wrapping_add(1);

        let mut buf = [0u8; 512];
        for seg in &pdus {
            let n = wms::encode_raw_send(self.txns.next(), seg, &mut buf).map_err(|_| ServiceError::Failed)?;
            let resp = self.transport.transact(wms::SERVICE_ID, &buf[..n])?;
            wms::decode_raw_send(&resp).map_err(|_| ServiceError::Failed)?;
        }

        let id = self.next_sms_id;
        self.next_sms_id = self.next_sms_id.wrapping_add(1).max(1);
        let parts = pdus.len() as u8;
        self.push_stored_sms(StoredSms {
            id,
            incoming: false,
            peer: String::from(to),
            timestamp: String::from("outgoing"),
            parts,
            complete: true,
            unread: false,
            body: String::from(body),
        });
        // Mandatory audit log for every outgoing SMS (MC-10.3); body text is not logged.
        self.log(format!(
            "[TELEPHONY] SMS SENT: id=#{} pid={} badge={:#x} to={} parts={} bytes={}",
            id, pid, badge, to, parts, body.len()
        ));
        Ok(id)
    }

    /// Processes an incoming QMI WMS `EVENT_REPORT_IND`, reassembling multipart PDUs and sending `SEND_ACK`.
    pub fn handle_wms_indication(&mut self, ind: &[u8]) -> Result<Option<u32>, ServiceError> {
        let ev = wms::decode_event_report_ind(ind).map_err(|_| ServiceError::Failed)?;
        match ev {
            EventReport::TransferRouteMt { ack_required, transaction_id, pdu, .. } => {
                let decoded = pdu::decode_deliver(&pdu, true).map_err(|_| ServiceError::Invalid)?;
                let mut added_id = None;
                if let Some(msg) = self.assembler.push(decoded).map_err(|_| ServiceError::Invalid)? {
                    let id = self.next_sms_id;
                    self.next_sms_id = self.next_sms_id.wrapping_add(1).max(1);
                    self.push_stored_sms(StoredSms {
                        id,
                        incoming: true,
                        peer: msg.sender.clone(),
                        timestamp: msg.timestamp,
                        parts: msg.parts,
                        complete: true,
                        unread: true,
                        body: msg.body,
                    });
                    self.log(format!("[TELEPHONY] SMS RECEIVED: id=#{} from={} parts={}", id, msg.sender, msg.parts));
                    added_id = Some(id);
                }
                if ack_required {
                    let mut buf = [0u8; 64];
                    let n = wms::encode_send_ack(self.txns.next(), transaction_id, true, &mut buf)
                        .map_err(|_| ServiceError::Failed)?;
                    let resp = self.transport.transact(wms::SERVICE_ID, &buf[..n])?;
                    let _ = wms::decode_send_ack(&resp);
                }
                Ok(added_id)
            }
            EventReport::StoredMt { storage_type, memory_index } => {
                let mut buf = [0u8; 128];
                let n = wms::encode_raw_read(self.txns.next(), storage_type, memory_index, &mut buf)
                    .map_err(|_| ServiceError::Failed)?;
                let resp = self.transport.transact(wms::SERVICE_ID, &buf[..n])?;
                let read = wms::decode_raw_read(&resp).map_err(|_| ServiceError::Failed)?;
                let decoded = pdu::decode_deliver(&read.pdu, true).map_err(|_| ServiceError::Invalid)?;
                if let Some(msg) = self.assembler.push(decoded).map_err(|_| ServiceError::Invalid)? {
                    let id = self.next_sms_id;
                    self.next_sms_id = self.next_sms_id.wrapping_add(1).max(1);
                    self.push_stored_sms(StoredSms {
                        id,
                        incoming: true,
                        peer: msg.sender.clone(),
                        timestamp: msg.timestamp,
                        parts: msg.parts,
                        complete: true,
                        unread: true,
                        body: msg.body,
                    });
                    self.log(format!("[TELEPHONY] SMS STORED-MT READ: id=#{} from={}", id, msg.sender));
                    return Ok(Some(id));
                }
                Ok(None)
            }
        }
    }

    fn push_stored_sms(&mut self, msg: StoredSms) {
        if self.messages.len() >= MAX_STORED_SMS {
            self.messages.remove(0);
        }
        self.messages.push(msg);
    }

    pub fn list_sms(&mut self, badge: u64, pid: usize, from: u16) -> Result<Vec<StoredSms>, ServiceError> {
        self.require(badge, BADGE_READ, pid, "LIST_SMS")?;
        Ok(self.messages.iter().skip(from as usize).take(32).cloned().collect())
    }

    pub fn read_sms(&mut self, badge: u64, pid: usize, id: u32) -> Result<StoredSms, ServiceError> {
        self.require(badge, BADGE_READ, pid, "READ_SMS")?;
        let Some(m) = self.messages.iter_mut().find(|m| m.id == id) else {
            return Err(ServiceError::NotFound);
        };
        m.unread = false;
        Ok(m.clone())
    }

    pub fn delete_sms(&mut self, badge: u64, pid: usize, id: u32) -> Result<(), ServiceError> {
        self.require(badge, BADGE_SMS_SEND, pid, "DELETE_SMS")?;
        let Some(pos) = self.messages.iter().position(|m| m.id == id) else {
            return Err(ServiceError::NotFound);
        };
        self.messages.remove(pos);
        Ok(())
    }

    pub fn efs_status(&mut self, badge: u64, pid: usize) -> Result<(WriteBackPolicy, Vec<PartitionStats>), ServiceError> {
        self.require(badge, BADGE_READ, pid, "EFS_STATUS")?;
        Ok((self.rmtfs.policy(), self.rmtfs.partition_stats()))
    }

    pub fn sync_efs(
        &mut self,
        badge: u64,
        pid: usize,
        partition: &str,
        sink: &mut dyn SyncSink,
    ) -> Result<String, ServiceError> {
        self.require(badge, BADGE_EFS_SYNC, pid, "SYNC_EFS")?;
        match self.rmtfs.sync_partition(partition, sink) {
            Ok(digest) => {
                self.log(format!(
                    "[TELEPHONY] EFS SYNCED BY PID {} (BADGE {:#x}): part={} sha256={}",
                    pid, badge, partition, digest
                ));
                Ok(digest)
            }
            Err(SyncError::PolicyRamOnly) | Err(SyncError::ReadOnlyPartition) => Err(ServiceError::Denied),
            Err(SyncError::NotFound) => Err(ServiceError::NotFound),
            Err(SyncError::NotDirty) => Err(ServiceError::Invalid),
            Err(SyncError::SinkFailed(_)) => Err(ServiceError::Failed),
        }
    }
}
