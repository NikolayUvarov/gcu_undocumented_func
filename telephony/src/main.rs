#![no_std]
#![no_main]
// Ring 3 telephony service for the POCO C40 (JLQ JR510, 100005-MOB-0047).
// Serves `idl/telephony.wit` 1.0 on `Endpoint::SERVICE` with strict per-client IPC badge enforcement
// (MC-3.1), audit logging for SMS sends and EFS syncs (MC-10.3), and RAM-only default EFS policy.
// Refuses to touch hardware unless started with the POCO C40 modem compatible string.
extern crate alloc;

use alloc::vec::Vec;
use mind::abi::{BootInfo, CAP_GRANT, CAP_WRITE};
use mind::idl::codec::{List, Text};
use mind::idl::{telephony as idl, wire};
use mind::ipc::Endpoint;
use telephony::dms::OperatingMode;
use telephony::nas::{Rat, RegState};
use telephony::rmtfs::{RmtfsServer, SyncSink, WriteBackPolicy};
use telephony::service::{AbsentTransport, ServiceError, TelephonyCore, BADGE_READ};
use telephony::uim::SimState;

const TAG: &str = "[TELEPHONY]";
const COMPATIBLE: &str = "qcom,mss";
const RECEIVED: usize = 9;

struct NoopSink;
impl SyncSink for NoopSink {
    fn write_partition(&mut self, _name: &str, _data: &[u8], _sha256_hex: &str) -> Result<(), &'static str> {
        Err("no persistent EFS sink granted")
    }
}

fn to_text<const N: usize>(s: &str) -> Text<N> {
    let mut end = s.len().min(N);
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    Text::new(&s[..end]).unwrap_or_default()
}

fn map_err(e: ServiceError) -> idl::Error {
    match e {
        ServiceError::NoModem => idl::Error::NoModem,
        ServiceError::Denied => idl::Error::Denied,
        ServiceError::Busy => idl::Error::Busy,
        ServiceError::Invalid => idl::Error::Invalid,
        ServiceError::PinRequired => idl::Error::PinRequired,
        ServiceError::PinIncorrect => idl::Error::PinIncorrect,
        ServiceError::PinBlocked => idl::Error::PinBlocked,
        ServiceError::NotRegistered => idl::Error::NotRegistered,
        ServiceError::NotFound => idl::Error::NotFound,
        ServiceError::Failed => idl::Error::Failed,
        ServiceError::Unsupported => idl::Error::Unsupported,
    }
}

fn map_mode(m: OperatingMode) -> idl::OperatingMode {
    match m {
        OperatingMode::Online => idl::OperatingMode::Online,
        OperatingMode::LowPower => idl::OperatingMode::LowPower,
        OperatingMode::Offline => idl::OperatingMode::Offline,
        OperatingMode::FactoryTest => idl::OperatingMode::FactoryTest,
        OperatingMode::ShuttingDown => idl::OperatingMode::ShuttingDown,
        OperatingMode::Unknown(_) => idl::OperatingMode::Unknown,
    }
}

fn map_sim(s: SimState) -> idl::SimState {
    match s {
        SimState::Absent => idl::SimState::Absent,
        SimState::Present => idl::SimState::Present,
        SimState::PinRequired => idl::SimState::PinRequired,
        SimState::PukRequired => idl::SimState::PukRequired,
        SimState::Ready => idl::SimState::Ready,
        SimState::Error => idl::SimState::Error,
        SimState::Unknown => idl::SimState::Unknown,
    }
}

fn map_reg(r: RegState) -> idl::RegState {
    match r {
        RegState::NotRegistered => idl::RegState::NotRegistered,
        RegState::RegisteredHome => idl::RegState::RegisteredHome,
        RegState::Searching => idl::RegState::Searching,
        RegState::Denied => idl::RegState::Denied,
        RegState::RegisteredRoaming => idl::RegState::RegisteredRoaming,
        RegState::Unknown => idl::RegState::Unknown,
    }
}

fn map_rat(r: Rat) -> idl::Rat {
    match r {
        Rat::None => idl::Rat::None,
        Rat::Gsm => idl::Rat::Gsm,
        Rat::Umts => idl::Rat::Umts,
        Rat::Lte => idl::Rat::Lte,
        Rat::Nr5g => idl::Rat::Nr5g,
        Rat::Other(_) => idl::Rat::Other,
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("telephony — POCO C40 (JLQ JR510) cellular telephony service (idl/telephony.wit 1.0): rmtfs RAM EFS, QMI DMS/UIM/NAS/WMS, and SMS PDU.\nEmergency calls are NOT supported (MC-12.3).\nUsage: started by init with the modem compatible string (`qcom,mss`).");
    let compatible = mind::process::args_str().split_whitespace().find(|w| w.contains(',')).unwrap_or("");
    if compatible != COMPATIBLE {
        mind::println!(
            "{} {} IS NO MODEM THIS SERVICE OWNS: NOT DRIVEN",
            TAG,
            if compatible.is_empty() { "NO COMPATIBLE STRING" } else { compatible }
        );
        return;
    }

    let rmtfs = RmtfsServer::new(WriteBackPolicy::RamOnly, 0, 0, Vec::new());
    let mut core = TelephonyCore::new(AbsentTransport, rmtfs);
    let mut sink = NoopSink;
    let mut last_audit = 0usize;
    let reader = mind::ipc::mint_badged(Endpoint::SERVICE.0, CAP_WRITE | CAP_GRANT, BADGE_READ as u16).ok();

    mind::println!("{} SERVING telephony.wit 1.0 (EFS POLICY: RAM-ONLY; EMERGENCY CALLS: NOT SUPPORTED)", TAG);

    loop {
        let Ok(request) = Endpoint::SERVICE.recv(RECEIVED) else { continue };
        let badge = request.badge as u64;
        let pid = request.sender as usize;

        let _ = match idl::decode(&request, RECEIVED) {
            Ok((idl::Request::Status, call)) => {
                let res = core.status(badge, pid).map(|st| idl::ModemStatus {
                    mode: map_mode(st.mode),
                    sim: map_sim(st.sim),
                    pin_retries: st.pin_retries,
                    reg: map_reg(st.reg),
                    rat: map_rat(st.rat),
                    rssi_neg_dbm: st.rssi_neg_dbm,
                    operator: to_text(&st.operator),
                    imei: to_text(&st.imei),
                    revision: to_text(&st.revision),
                    smsc: to_text(&st.smsc),
                    emergency_calls_supported: false,
                });
                match res {
                    Ok(ref v) => idl::reply_status(call, Ok(v)),
                    Err(e) => idl::reply_status(call, Err(map_err(e))),
                }
            }
            Ok((idl::Request::SetRadio { online }, call)) => {
                idl::reply_set_radio(call, core.set_radio(badge, pid, online).map(map_mode).map_err(map_err))
            }
            Ok((idl::Request::UnlockPin { pin }, call)) => {
                idl::reply_unlock_pin(call, core.unlock_pin(badge, pid, pin.as_str()).map(map_sim).map_err(map_err))
            }
            Ok((idl::Request::SendSms { to, body }, call)) => {
                idl::reply_send_sms(call, core.send_sms(badge, pid, to.as_str(), body.as_str()).map_err(map_err))
            }
            Ok((idl::Request::ListSms { from }, call)) => {
                match core.list_sms(badge, pid, from) {
                    Ok(items) => {
                        let mut out = [idl::SmsSummary::default(); 32];
                        let n = items.len().min(32);
                        for (dst, src) in out.iter_mut().zip(items.iter().take(n)) {
                            *dst = idl::SmsSummary {
                                id: src.id,
                                direction: if src.incoming { idl::SmsDirection::Incoming } else { idl::SmsDirection::Outgoing },
                                peer: to_text(&src.peer),
                                timestamp: to_text(&src.timestamp),
                                parts: src.parts,
                                complete: src.complete,
                                unread: src.unread,
                                preview: to_text(&src.body),
                            };
                        }
                        idl::reply_list_sms(call, Ok(&out[..n]))
                    }
                    Err(e) => idl::reply_list_sms(call, Err(map_err(e))),
                }
            }
            Ok((idl::Request::ReadSms { id }, call)) => {
                match core.read_sms(badge, pid, id) {
                    Ok(src) => {
                        let msg = idl::SmsMessage {
                            id: src.id,
                            direction: if src.incoming { idl::SmsDirection::Incoming } else { idl::SmsDirection::Outgoing },
                            peer: to_text(&src.peer),
                            timestamp: to_text(&src.timestamp),
                            parts: src.parts,
                            complete: src.complete,
                            unread: src.unread,
                            body: to_text(&src.body),
                        };
                        idl::reply_read_sms(call, Ok(&msg))
                    }
                    Err(e) => idl::reply_read_sms(call, Err(map_err(e))),
                }
            }
            Ok((idl::Request::DeleteSms { id }, call)) => {
                idl::reply_delete_sms(call, core.delete_sms(badge, pid, id).map_err(map_err))
            }
            Ok((idl::Request::EfsStatus, call)) => {
                match core.efs_status(badge, pid) {
                    Ok((policy, parts)) => {
                        let mut list: List<idl::EfsPartition, 4> = List::default();
                        for p in parts.iter().take(4) {
                            list.push(idl::EfsPartition {
                                name: to_text(p.name),
                                sectors: p.sectors,
                                read_only: p.read_only,
                                dirty: p.dirty,
                                reads: p.reads,
                                writes: p.writes,
                                syncs: p.syncs,
                            });
                        }
                        let st = idl::EfsStatus {
                            policy: match policy {
                                WriteBackPolicy::RamOnly => idl::EfsPolicy::RamOnly,
                                WriteBackPolicy::ExplicitLoggedSync => idl::EfsPolicy::ExplicitLoggedSync,
                            },
                            partitions: list,
                        };
                        idl::reply_efs_status(call, Ok(&st))
                    }
                    Err(e) => idl::reply_efs_status(call, Err(map_err(e))),
                }
            }
            Ok((idl::Request::SyncEfs { partition }, call)) => {
                match core.sync_efs(badge, pid, partition.as_str(), &mut sink) {
                    Ok(digest) => idl::reply_sync_efs(call, Ok(digest.as_str())),
                    Err(e) => idl::reply_sync_efs(call, Err(map_err(e))),
                }
            }
            Ok((idl::Request::Reader, call)) => {
                match core.can_mint_reader(badge, pid) {
                    Ok(()) => idl::reply_reader(call, reader.ok_or(idl::Error::Unsupported)),
                    Err(e) => idl::reply_reader(call, Err(map_err(e))),
                }
            }
            Err(reason) if request.is_call => wire::reject(reason),
            Err(_) => Ok(()),
        };

        // Emit any newly recorded audit lines to the system log (MC-10.3).
        let log = core.audit_log();
        if log.len() > last_audit {
            for line in &log[last_audit..] {
                mind::println!("{}", line);
            }
            last_audit = log.len();
        }
    }
}
