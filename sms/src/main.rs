#![no_std]
#![no_main]
// Minimal console client for `idl/telephony.wit` 1.0 (100005-MOB-0047).
// Connects to the `telephony` service endpoint lent in `SLOT_DEV0` (until KRN assigns a dedicated
// `SLOT_TELEPHONY`), or runs against a synthetic in-memory stand-in with `--demo`.
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, SLOT_DEV0};
use mind::idl::telephony;
use mind::ipc::Endpoint;
use sms::cli::{
    self, ApiError, EfsPartView, EfsView, SmsMessageView, SmsSummaryView, StatusView,
    TelephonyClient,
};
use sms::demo::DemoClient;

struct ServiceClient(Endpoint);

fn map_err(e: telephony::Error) -> ApiError {
    match e {
        telephony::Error::NoModem => ApiError::NoModem,
        telephony::Error::Denied => ApiError::Denied,
        telephony::Error::Busy => ApiError::Busy,
        telephony::Error::Invalid => ApiError::Invalid,
        telephony::Error::PinRequired => ApiError::PinRequired,
        telephony::Error::PinIncorrect => ApiError::PinIncorrect,
        telephony::Error::PinBlocked => ApiError::PinBlocked,
        telephony::Error::NotRegistered => ApiError::NotRegistered,
        telephony::Error::NotFound => ApiError::NotFound,
        telephony::Error::Failed => ApiError::Failed,
        telephony::Error::Unsupported => ApiError::Unsupported,
    }
}

fn mode_name(m: telephony::OperatingMode) -> &'static str {
    match m {
        telephony::OperatingMode::Online => "online",
        telephony::OperatingMode::LowPower => "low-power",
        telephony::OperatingMode::Offline => "offline",
        telephony::OperatingMode::FactoryTest => "factory-test",
        telephony::OperatingMode::ShuttingDown => "shutting-down",
        telephony::OperatingMode::Unknown => "unknown",
    }
}

fn sim_name(s: telephony::SimState) -> &'static str {
    match s {
        telephony::SimState::Absent => "absent",
        telephony::SimState::Present => "present",
        telephony::SimState::PinRequired => "pin-required",
        telephony::SimState::PukRequired => "puk-required",
        telephony::SimState::Ready => "ready",
        telephony::SimState::Error => "error",
        telephony::SimState::Unknown => "unknown",
    }
}

fn reg_name(r: telephony::RegState) -> &'static str {
    match r {
        telephony::RegState::NotRegistered => "not-registered",
        telephony::RegState::RegisteredHome => "registered-home",
        telephony::RegState::Searching => "searching",
        telephony::RegState::Denied => "denied",
        telephony::RegState::RegisteredRoaming => "registered-roaming",
        telephony::RegState::Unknown => "unknown",
    }
}

fn rat_name(r: telephony::Rat) -> &'static str {
    match r {
        telephony::Rat::None => "none",
        telephony::Rat::Gsm => "gsm",
        telephony::Rat::Umts => "umts",
        telephony::Rat::Lte => "lte",
        telephony::Rat::Nr5g => "nr5g",
        telephony::Rat::Other => "other",
    }
}

fn policy_name(p: telephony::EfsPolicy) -> &'static str {
    match p {
        telephony::EfsPolicy::RamOnly => "ram-only",
        telephony::EfsPolicy::ExplicitLoggedSync => "explicit-logged-sync",
    }
}

impl TelephonyClient for ServiceClient {
    fn status(&mut self) -> Result<StatusView, ApiError> {
        let st = telephony::status(self.0).map_err(|_| ApiError::Ipc)?.map_err(map_err)?;
        Ok(StatusView {
            mode: mode_name(st.mode),
            sim: sim_name(st.sim),
            pin_retries: st.pin_retries,
            reg: reg_name(st.reg),
            rat: rat_name(st.rat),
            rssi_neg_dbm: st.rssi_neg_dbm,
            operator: String::from(st.operator.as_str()),
            imei: String::from(st.imei.as_str()),
            revision: String::from(st.revision.as_str()),
            smsc: String::from(st.smsc.as_str()),
            emergency_calls_supported: st.emergency_calls_supported,
        })
    }

    fn set_radio(&mut self, online: bool) -> Result<&'static str, ApiError> {
        let m = telephony::set_radio(self.0, online).map_err(|_| ApiError::Ipc)?.map_err(map_err)?;
        Ok(mode_name(m))
    }

    fn unlock_pin(&mut self, pin: &str) -> Result<&'static str, ApiError> {
        let s = telephony::unlock_pin(self.0, pin).map_err(|_| ApiError::Ipc)?.map_err(map_err)?;
        Ok(sim_name(s))
    }

    fn send_sms(&mut self, to: &str, body: &str) -> Result<u32, ApiError> {
        telephony::send_sms(self.0, to, body).map_err(|_| ApiError::Ipc)?.map_err(map_err)
    }

    fn list_sms(&mut self, from: u16) -> Result<Vec<SmsSummaryView>, ApiError> {
        let list = telephony::list_sms(self.0, from).map_err(|_| ApiError::Ipc)?.map_err(map_err)?;
        let mut out = Vec::with_capacity(list.len());
        for m in list.as_slice() {
            out.push(SmsSummaryView {
                id: m.id,
                incoming: m.direction == telephony::SmsDirection::Incoming,
                peer: String::from(m.peer.as_str()),
                timestamp: String::from(m.timestamp.as_str()),
                parts: m.parts,
                complete: m.complete,
                unread: m.unread,
                preview: String::from(m.preview.as_str()),
            });
        }
        Ok(out)
    }

    fn read_sms(&mut self, id: u32) -> Result<SmsMessageView, ApiError> {
        let m = telephony::read_sms(self.0, id).map_err(|_| ApiError::Ipc)?.map_err(map_err)?;
        Ok(SmsMessageView {
            id: m.id,
            incoming: m.direction == telephony::SmsDirection::Incoming,
            peer: String::from(m.peer.as_str()),
            timestamp: String::from(m.timestamp.as_str()),
            parts: m.parts,
            complete: m.complete,
            body: String::from(m.body.as_str()),
        })
    }

    fn delete_sms(&mut self, id: u32) -> Result<(), ApiError> {
        telephony::delete_sms(self.0, id).map_err(|_| ApiError::Ipc)?.map_err(map_err)
    }

    fn efs_status(&mut self) -> Result<EfsView, ApiError> {
        let efs = telephony::efs_status(self.0).map_err(|_| ApiError::Ipc)?.map_err(map_err)?;
        let mut parts = Vec::with_capacity(efs.partitions.len());
        for p in efs.partitions.as_slice() {
            parts.push(EfsPartView {
                name: String::from(p.name.as_str()),
                sectors: p.sectors,
                read_only: p.read_only,
                dirty: p.dirty,
                reads: p.reads,
                writes: p.writes,
                syncs: p.syncs,
            });
        }
        Ok(EfsView { policy: policy_name(efs.policy), partitions: parts })
    }

    fn sync_efs(&mut self, partition: &str) -> Result<String, ApiError> {
        let digest = telephony::sync_efs(self.0, partition).map_err(|_| ApiError::Ipc)?.map_err(map_err)?;
        Ok(String::from(digest.as_str()))
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("sms — minimal console client for MIND Core telephony (idl/telephony.wit 1.0): modem/SIM/network status, SMS send/list/read/delete, and EFS status.\nEmergency calls are NOT supported (MC-12.3).\nUsage: sms [--demo] status | radio <on|off> | unlock <pin> | send <to> <text...> | list [from] | read <id> | delete <id> | efs | sync <partition>");
    let (demo, command) = match cli::parse(mind::process::args_str()) {
        Ok(v) => v,
        Err(usage) => {
            mind::println!("{}", usage);
            mind::process::exit_with(cli::EXIT_USAGE);
        }
    };
    let mut demo_client = DemoClient::new();
    let mut svc_client = ServiceClient(Endpoint(SLOT_DEV0));
    let held = mind::dev::cap_info(SLOT_DEV0).0 == CAP_KIND_ENDPOINT;
    if !demo && !held {
        mind::println!("[SMS] NO TELEPHONY SERVICE CLIENT IN SLOT_DEV0 (USE --demo WITHOUT A MODEM)");
        mind::process::exit_with(cli::EXIT_NO_SERVICE);
    }
    let client: &mut dyn TelephonyClient = if demo { &mut demo_client } else { &mut svc_client };
    let (code, output) = cli::run(&command, client);
    mind::println!("{}", output);
    mind::process::exit_with(code);
}
