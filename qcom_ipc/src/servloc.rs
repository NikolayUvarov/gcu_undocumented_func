//! Qualcomm QMI Service Locator (`servreg_loc`, service 0x40, version 0x101, instance 0) (100005-MOB-0045).
//! Answers `GET_DOMAIN_LIST` (0x21), `INDICATION_REGISTER` (0x20) and `PFR` (0x24) from a static domain table.
//! Layout follows BSD-3-Clause `linux-msm/pd-mapper`; `JR510_DOMAINS` matches the phone's `modemr.jsn` and `modemuw.jsn`.
#![allow(dead_code)]

use crate::qmi::{self, MsgType, QmiResult, TlvReader, TlvWriter, ERR_MALFORMED_MSG, ERR_NOT_SUPPORTED};
use crate::qrtr::encode_instance;

pub const SERVICE_ID: u32 = 0x40;
/// `pd-mapper` publishes service 64 with version 1, instance 1 -> QRTR instance word 0x101.
pub const INSTANCE_WORD: u32 = encode_instance(1, 1);
pub const DEFAULT_PORT: u32 = 0x40;

pub const MSG_IND_REGISTER: u16 = 0x0020;
pub const MSG_GET_DOMAIN_LIST: u16 = 0x0021;
pub const MSG_PFR: u16 = 0x0024;

/// One protection-domain record mapping a service name to a PD name and QMI instance ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DomainRecord {
    pub service: &'static str,
    pub domain: &'static str,
    pub instance_id: u32,
    pub service_data_valid: bool,
    pub service_data: u32,
}

/// Exact POCO C40 (JR510) domain table from `NON-HLOS.bin`'s `image/modemr.jsn` and `image/modemuw.jsn`.
pub const JR510_DOMAINS: &[DomainRecord] = &[
    DomainRecord { service: "tms/servreg", domain: "msm/modem/root_pd", instance_id: 180, service_data_valid: false, service_data: 0 },
    DomainRecord { service: "tms/pdr_enabled", domain: "msm/modem/root_pd", instance_id: 180, service_data_valid: false, service_data: 0 },
    DomainRecord { service: "gps/gps_service", domain: "msm/modem/root_pd", instance_id: 180, service_data_valid: false, service_data: 0 },
    DomainRecord { service: "kernel/elf_loader", domain: "msm/modem/wlan_pd", instance_id: 180, service_data_valid: false, service_data: 0 },
    DomainRecord { service: "tms/servreg", domain: "msm/modem/wlan_pd", instance_id: 180, service_data_valid: false, service_data: 0 },
    DomainRecord { service: "wlan/fw", domain: "msm/modem/wlan_pd", instance_id: 180, service_data_valid: false, service_data: 0 },
];

/// Stateless QMI Service Locator responder backed by a domain record table.
pub struct ServLoc<'a> {
    pub domains: &'a [DomainRecord],
    pub db_rev_count: u16,
}

impl<'a> ServLoc<'a> {
    pub const fn new(domains: &'a [DomainRecord]) -> Self { Self { domains, db_rev_count: 1 } }
    pub const fn jr510() -> Self { Self::new(JR510_DOMAINS) }

    /// Handles one incoming QMI request for service 0x40 and encodes the QMI response into `out`.
    pub fn handle(&self, req: &[u8], out: &mut [u8]) -> Result<usize, qmi::Error> {
        let (hdr, reader) = TlvReader::parse(req)?;
        let mut w = TlvWriter::new(out, MsgType::Response, hdr.txn_id, hdr.msg_id)?;
        match hdr.msg_id {
            MSG_IND_REGISTER | MSG_PFR => {
                w.result(QmiResult::SUCCESS)?;
                w.finish()
            }
            MSG_GET_DOMAIN_LIST => {
                let Some(service) = reader.find_str(0x01) else {
                    w.result(QmiResult::failure(ERR_MALFORMED_MSG))?;
                    return w.finish();
                };
                let offset = reader.find_u32(0x10).unwrap_or(0) as usize;
                let total = self.domains.iter().filter(|d| d.service == service).count();
                let count = total.saturating_sub(offset).min(32);

                w.result(QmiResult::SUCCESS)?;
                w.u16(0x10, total as u16)?;
                w.u16(0x11, self.db_rev_count)?;
                w.write_tlv(0x12, |sub| {
                    sub.u8(count as u8)?;
                    for d in self.domains.iter().filter(|d| d.service == service).skip(offset).take(count) {
                        sub.str_u8(d.domain)?;
                        sub.u32(d.instance_id)?;
                        sub.bool(d.service_data_valid)?;
                        sub.u32(d.service_data)?;
                    }
                    Ok(())
                })?;
                w.finish()
            }
            _ => {
                w.result(QmiResult::failure(ERR_NOT_SUPPORTED))?;
                w.finish()
            }
        }
    }
}
