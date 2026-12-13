//! Synthetic in-memory stand-in telephony client (`sms --demo`, 100005-MOB-0047).
//! Uses synthetic test identifiers only; never holds real device EFS or IMEI data.
use crate::cli::{ApiError, EfsPartView, EfsView, SmsMessageView, SmsSummaryView, StatusView, TelephonyClient};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

pub struct DemoClient {
    online: bool,
    sim_ready: bool,
    next_id: u32,
    messages: Vec<(SmsMessageView, bool)>,
}

impl DemoClient {
    pub fn new() -> Self {
        let welcome = SmsMessageView {
            id: 1,
            incoming: true,
            peer: String::from("MIND"),
            timestamp: String::from("2026-12-13 18:30:00+00:00"),
            parts: 1,
            complete: true,
            body: String::from("Synthetic demo SMS (no modem attached)."),
        };
        Self {
            online: true,
            sim_ready: true,
            next_id: 2,
            messages: vec![(welcome, true)],
        }
    }
}

impl TelephonyClient for DemoClient {
    fn status(&mut self) -> Result<StatusView, ApiError> {
        Ok(StatusView {
            mode: if self.online { "online" } else { "low-power" },
            sim: if self.sim_ready { "ready" } else { "pin-required" },
            pin_retries: 3,
            reg: if self.online && self.sim_ready { "registered-home" } else { "not-registered" },
            rat: if self.online { "lte" } else { "none" },
            rssi_neg_dbm: if self.online { 71 } else { 0 },
            operator: String::from("MIND-DEMO"),
            imei: String::from("350000000000006"),
            revision: String::from("DEMO-MODEM-0.1"),
            smsc: String::from("+15550000000"),
            emergency_calls_supported: false,
        })
    }

    fn set_radio(&mut self, online: bool) -> Result<&'static str, ApiError> {
        self.online = online;
        Ok(if online { "online" } else { "low-power" })
    }

    fn unlock_pin(&mut self, pin: &str) -> Result<&'static str, ApiError> {
        if pin == "0000" {
            self.sim_ready = true;
            Ok("ready")
        } else {
            Err(ApiError::PinIncorrect)
        }
    }

    fn send_sms(&mut self, to: &str, body: &str) -> Result<u32, ApiError> {
        if !self.online {
            return Err(ApiError::NotRegistered);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.messages.push((
            SmsMessageView {
                id,
                incoming: false,
                peer: String::from(to),
                timestamp: String::from("2026-12-13 18:31:00+00:00"),
                parts: 1,
                complete: true,
                body: String::from(body),
            },
            false,
        ));
        Ok(id)
    }

    fn list_sms(&mut self, from: u16) -> Result<Vec<SmsSummaryView>, ApiError> {
        let mut out = Vec::new();
        for (m, unread) in self.messages.iter().skip(from as usize).take(32) {
            let preview: String = m.body.chars().take(48).collect();
            out.push(SmsSummaryView {
                id: m.id,
                incoming: m.incoming,
                peer: m.peer.clone(),
                timestamp: m.timestamp.clone(),
                parts: m.parts,
                complete: m.complete,
                unread: *unread,
                preview,
            });
        }
        Ok(out)
    }

    fn read_sms(&mut self, id: u32) -> Result<SmsMessageView, ApiError> {
        for (m, unread) in &mut self.messages {
            if m.id == id {
                *unread = false;
                return Ok(m.clone());
            }
        }
        Err(ApiError::NotFound)
    }

    fn delete_sms(&mut self, id: u32) -> Result<(), ApiError> {
        let Some(pos) = self.messages.iter().position(|(m, _)| m.id == id) else {
            return Err(ApiError::NotFound);
        };
        self.messages.remove(pos);
        Ok(())
    }

    fn efs_status(&mut self) -> Result<EfsView, ApiError> {
        Ok(EfsView {
            policy: "ram-only",
            partitions: vec![
                EfsPartView { name: String::from("modemst1"), sectors: 6144, read_only: false, dirty: false, reads: 12, writes: 0, syncs: 0 },
                EfsPartView { name: String::from("modemst2"), sectors: 6144, read_only: false, dirty: false, reads: 12, writes: 0, syncs: 0 },
                EfsPartView { name: String::from("fsg"), sectors: 6144, read_only: true, dirty: false, reads: 4, writes: 0, syncs: 0 },
                EfsPartView { name: String::from("fsc"), sectors: 256, read_only: false, dirty: false, reads: 2, writes: 0, syncs: 0 },
            ],
        })
    }

    fn sync_efs(&mut self, _partition: &str) -> Result<String, ApiError> {
        Err(ApiError::Denied)
    }
}
