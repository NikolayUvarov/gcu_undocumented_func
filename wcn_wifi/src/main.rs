#![no_std]
#![no_main]
// Ring-3 Wi-Fi service for the POCO C40's integrated Qualcomm WCN3990 behind the JR510 modem (100005-MOB-0045).
// Strictly refuses to run unless started with compatible "qcom,icnss" AND lent the phone's exact JR510 physical
// regions (RPM message RAM, SMEM, TCSR mutex, APCS IPC, wlan_msa), so a stray start on any other machine touches
// nothing. Drives W4 (RPM votes over glink-rpm), W5 (SMEM v12, GLINK-SMEM, SMP2P, QRTR, Service Locator, TFTP
// for wlanmdsp.mbn from SLOT_VFS), and W6 (WLFW QMI client). Nothing here has run on the phone yet (MC-12.1).
use core::mem::MaybeUninit;
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, SLOT_DEV0, SLOT_VFS};
use mind::dev::{cap_info, Mmio};
use mind::fs::File;

pub use qcom_ipc;

mod ce;
mod htc;
mod jr510;
mod wlfw;
mod wmi_htt;

use jr510::{
    verify_jr510, verify_region, GuardError, SlotGrant, APCS_BIT_MPSS_GLINK, APCS_BIT_MPSS_SMP2P,
    APCS_BIT_RPM_GLINK, APCS_IPC_REG_OFFSET, FIRMWARE_VFS_PREFIX, JR510_VOTES, OPTIONAL_CE_REGION,
    SLOT_APCS, SLOT_RPM_RAM, SLOT_SMEM, SLOT_TCSR, TCSR_AP_PROC_ID, TCSR_SMEM_LOCK_OFFSET,
    WLAN_MSA_BASE, WLAN_MSA_SIZE,
};
use qcom_ipc::glink::{Event as GlinkEvent, Glink, JR510_IPCRTR_INTENTS};
use qcom_ipc::glink_rpm;
use qcom_ipc::glink_smem::{self, DEFAULT_FIFO_SIZE};
use qcom_ipc::qrtr::{Router, RxEvent, LOCAL_NODE_AP};
use qcom_ipc::rpm::{self, Request as RpmRequest};
use qcom_ipc::servloc::{self, ServLoc};
use qcom_ipc::shm::{Doorbell, Shared};
use qcom_ipc::smem::{Smem, TcsrMutex, HOST_APPS, HOST_MODEM, ITEM_SMP2P_APPS_TO_MODEM, ITEM_SMP2P_MODEM_TO_APPS};
use qcom_ipc::smp2p::{InboundChange, Smp2p, ITEM_SIZE as SMP2P_SIZE};
use qcom_ipc::tftp::{self, FileStore, TftpServer};
use wlfw::{Stage as WlfwStage, WlfwClient};

const TAG: &str = "[WCN_WIFI]";
const MAX_BDF_SIZE: usize = 32 * 1024; // stock JR510 bdwlan.bin is 26328 bytes

/// Static scratch buffers in `.bss` so the ring-3 service stack stays small.
struct Scratch {
    mpss_glink: MaybeUninit<Glink<0x4400>>,
    qrtr_tx: [u8; 8256],
    rx_copy: [u8; 8256],
    qmi_buf: [u8; 6400],
    tftp_buf: [u8; 8200],
    bdf_buf: [u8; MAX_BDF_SIZE],
}

static mut SCRATCH: Scratch = Scratch {
    mpss_glink: MaybeUninit::uninit(),
    qrtr_tx: [0; 8256],
    rx_copy: [0; 8256],
    qmi_buf: [0; 6400],
    tftp_buf: [0; 8200],
    bdf_buf: [0; MAX_BDF_SIZE],
};

/// Adapts MIND's `Mmio` capability mapping to `qcom_ipc::shm::Shared` (aligned 32-bit device accesses).
struct MmioShared(Mmio);
impl Shared for MmioShared {
    fn len(&self) -> usize { self.0.len() }
    fn read32(&self, at: usize) -> u32 { self.0.read32(at) }
    fn write32(&mut self, at: usize, value: u32) { self.0.write32(at, value) }
}

/// Writes `1 << bit` to the JR510 APCS IPC register (`0x3450E2FC` = page + `0x2FC`).
struct MmioBell<'a> {
    apcs: &'a Mmio,
    bit: u32,
}
impl Doorbell for MmioBell<'_> {
    fn ring(&mut self) { self.apcs.write32(APCS_IPC_REG_OFFSET, 1u32 << self.bit); }
}

/// Read-only firmware file provider backed by MIND's `SLOT_VFS`.
struct VfsStore;
impl FileStore for VfsStore {
    fn size(&mut self, path: &str) -> Option<usize> { File::open(path).ok().map(|f| f.size()) }
    fn read_at(&mut self, path: &str, offset: usize, out: &mut [u8]) -> Option<usize> {
        File::open(path).ok()?.read_at(offset, out).ok()
    }
}

fn query_slot(slot: usize) -> SlotGrant {
    let (kind, base, size) = cap_info(slot);
    SlotGrant { kind, base, size }
}

fn load_bdf(store: &mut VfsStore, cap: &wlfw::Capabilities, dst: &mut [u8]) -> Option<usize> {
    let mut name_buf = [0u8; 16];
    let preferred = cap.bdf_filename(&mut name_buf);
    for candidate in [preferred, "bdwlan.bin"] {
        let mut path = [0u8; 64];
        let pfx = FIRMWARE_VFS_PREFIX.as_bytes();
        let name = candidate.as_bytes();
        if pfx.len() + name.len() > path.len() { continue; }
        path[..pfx.len()].copy_from_slice(pfx);
        path[pfx.len()..pfx.len() + name.len()].copy_from_slice(name);
        let Ok(pstr) = core::str::from_utf8(&path[..pfx.len() + name.len()]) else { continue };
        if let Some(sz) = store.size(pstr) {
            if sz > 0 && sz <= dst.len() {
                if let Some(got) = store.read_at(pstr, 0, &mut dst[..sz]) {
                    if got == sz { return Some(sz); }
                }
            }
        }
    }
    None
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("wcn_wifi — POCO C40 (JR510) integrated WCN3990 Wi-Fi service (W4-W7: RPM, SMEM/GLINK/SMP2P, QRTR, ServLoc, TFTP, WLFW).\nRefuses to run unless lent the exact JR510 regions.");
    let compatible = mind::process::args_str().split_whitespace().find(|w| w.contains(',')).unwrap_or("");
    if let Err(err) = verify_jr510(compatible, query_slot) {
        match err {
            GuardError::BadCompatible => mind::println!("{} COMPATIBLE '{}' IS NOT '{}': NOT DRIVEN", TAG, compatible, jr510::COMPATIBLE),
            GuardError::WrongKind(r) => mind::println!("{} REGION {} HAS WRONG CAPABILITY KIND: NOT DRIVEN", TAG, r),
            GuardError::WrongBase(r, b) => mind::println!("{} REGION {} BASE {:#x} DOES NOT MATCH JR510: NOT DRIVEN", TAG, r, b),
            GuardError::WrongSize(r, s) => mind::println!("{} REGION {} SIZE {:#x} DOES NOT MATCH JR510: NOT DRIVEN", TAG, r, s),
        }
        return;
    }

    let (Ok(rpm_ram), Ok(smem_mmio), Ok(tcsr_mmio), Ok(apcs_mmio)) = (
        Mmio::map(SLOT_RPM_RAM),
        Mmio::map(SLOT_SMEM),
        Mmio::map(SLOT_TCSR),
        Mmio::map(SLOT_APCS),
    ) else {
        mind::println!("{} FAILED TO MAP JR510 REGIONS: NOT DRIVEN", TAG);
        return;
    };
    let has_vfs = cap_info(SLOT_VFS).0 == CAP_KIND_ENDPOINT;
    let has_ce = verify_region(query_slot(SLOT_DEV0), &OPTIONAL_CE_REGION).is_ok();
    mind::println!("{} JR510 GRANTS VERIFIED (vfs={}, ce={}); STARTING W4 RPM VOTES", TAG, has_vfs, has_ce);

    // W4: glink-rpm + RPM-SMD v0 votes.
    let Ok(mut rpm_link) = glink_rpm::open_link(MmioShared(rpm_ram), MmioBell { apcs: &apcs_mmio, bit: APCS_BIT_RPM_GLINK }) else {
        mind::println!("{} W4: NO VALID GLINK-RPM TOC IN MESSAGE RAM", TAG);
        return;
    };
    let mut rpm_glink: Glink<1024> = Glink::new(true);
    if rpm_glink.start(&mut rpm_link).is_err() {
        mind::println!("{} W4: FAILED TO SEND GLINK-RPM VERSION", TAG);
        return;
    }
    let mut rpm_ch = None;
    for _ in 0..2000 {
        if let Ok(Some(GlinkEvent::VersionReady { .. })) = rpm_glink.poll_one(&mut rpm_link) {
            if let Ok(ch) = rpm_glink.open_channel(&mut rpm_link, rpm::CHANNEL_NAME.as_bytes()) {
                rpm_ch = Some(ch);
            }
        }
        if let Some(ch) = rpm_ch {
            if rpm_glink.is_channel_open(ch) { break; }
        }
        mind::time::sleep(1);
    }
    let Some(rpm_ch) = rpm_ch.filter(|&c| rpm_glink.is_channel_open(c)) else {
        mind::println!("{} W4: RPM CHANNEL rpm_requests DID NOT OPEN", TAG);
        return;
    };
    let mut rpm_wire = [0u8; 128];
    for (idx, vote) in JR510_VOTES.iter().enumerate() {
        let msg_id = (idx + 1) as u32;
        let Ok(len) = rpm::encode_request(&RpmRequest {
            msg_id,
            set: vote.set,
            resource_type: vote.resource_type,
            resource_id: vote.resource_id,
            kvps: vote.kvps,
        }, &mut rpm_wire) else { continue };
        let _ = rpm_glink.send(&mut rpm_link, rpm_ch, &rpm_wire[..len]);
        let mut acked = false;
        for _ in 0..500 {
            if let Ok(Some(GlinkEvent::Data { .. })) = rpm_glink.poll_one(&mut rpm_link) {
                if let Ok(resp) = rpm::decode_response(rpm_glink.last_rx()) {
                    if resp.msg_id == msg_id {
                        if resp.is_ok() { acked = true; }
                        else { mind::println!("{} W4: VOTE '{}' REFUSED BY RPM", TAG, vote.label); }
                        break;
                    }
                }
            }
            mind::time::sleep(1);
        }
        if !acked {
            mind::println!("{} W4: VOTE '{}' TIMED OUT", TAG, vote.label);
            return;
        }
    }
    mind::println!("{} W4: ALL {} JR510 RPM VOTES ACKNOWLEDGED", TAG, JR510_VOTES.len());

    // W5: SMEM v12, SMP2P (in=435, out=428), GLINK-SMEM (478/479/480), QRTR + ServLoc + TFTP.
    let Ok(mut smem) = Smem::open(MmioShared(smem_mmio)) else {
        mind::println!("{} W5: SMEM v12 HEADER OR $TOC INVALID", TAG);
        return;
    };
    if let Some(soc) = smem.socinfo() {
        mind::println!("{} W5: SMEM v{} READY (socinfo fmt={:#x} id={} ver={:#x})", TAG, smem.version, soc.format, soc.id, soc.version);
    }
    let mut tcsr = TcsrMutex::new(MmioShared(tcsr_mmio), TCSR_SMEM_LOCK_OFFSET, TCSR_AP_PROC_ID);
    let Ok(fifos) = glink_smem::setup_fifos(&mut smem, &mut tcsr, HOST_MODEM, DEFAULT_FIFO_SIZE, 1000) else {
        mind::println!("{} W5: FAILED TO ALLOCATE/ADOPT GLINK-SMEM FIFOS", TAG);
        return;
    };

    let smp_in = smem.get(HOST_APPS, HOST_MODEM, ITEM_SMP2P_MODEM_TO_APPS).ok().flatten().map(|i| i.offset);
    let mut smp = smem.alloc(&mut tcsr, HOST_APPS, HOST_MODEM, ITEM_SMP2P_APPS_TO_MODEM, SMP2P_SIZE, 1000).ok().and_then(|out| {
        let mut s = Smp2p::init(&mut smem.shm, out.offset, smp_in, HOST_APPS, HOST_MODEM, MmioBell { apcs: &apcs_mmio, bit: APCS_BIT_MPSS_SMP2P }).ok()?;
        let _ = s.add_outbound(&mut smem.shm, b"master-kernel");
        // Live JR510 boot (`mob41-w5j-wlfw`) requires SMP2P "ipa"=0x1 so modem ipa_dl does not watchdog-reset.
        if let Ok(ipa) = s.add_outbound(&mut smem.shm, b"ipa") {
            let _ = s.update_outbound(&mut smem.shm, ipa, 0x1, 0);
        }
        Some(s)
    });

    // Single-threaded service owns SCRATCH exclusively for the rest of its lifetime.
    let scratch = unsafe { &mut *core::ptr::addr_of_mut!(SCRATCH) };
    let mpss_glink = scratch.mpss_glink.write(Glink::new(false));
    let mut mpss_link = glink_smem::open_link(smem.shm, fifos, MmioBell { apcs: &apcs_mmio, bit: APCS_BIT_MPSS_GLINK });
    let _ = mpss_glink.start(&mut mpss_link);

    let mut router = Router::new(LOCAL_NODE_AP);
    let _ = router.register_server(servloc::SERVICE_ID, servloc::INSTANCE_WORD, servloc::DEFAULT_PORT);
    let _ = router.register_server(tftp::SERVICE_ID, tftp::INSTANCE_WORD, tftp::DEFAULT_PORT);
    let servloc = ServLoc::jr510();
    let mut tftp_srv = TftpServer::new(FIRMWARE_VFS_PREFIX, 8192);
    let mut store = VfsStore;

    let wlfw_port = router.alloc_port();
    let mut wlfw_client = WlfwClient::new(WLAN_MSA_BASE as u64, WLAN_MSA_SIZE as u32);
    let mut bdf_len = 0usize;
    let mut ipcrtr_ch: Option<u16> = None;
    let mut smp_changes = [InboundChange { name: [0; 16], name_len: 0, old: 0, new: 0 }; 4];

    mind::println!("{} W5/W6: POLLING MPSS GLINK, QRTR, SERVLOC, TFTP AND WLFW", TAG);
    loop {
        if let Some(ref mut s) = smp {
            let n = s.poll(&mut mpss_link.shm, &mut smp_changes);
            for ch in &smp_changes[..n] {
                if ch.name_bytes() == b"wlan" && (ch.raised() & 0b11) != 0 {
                    mind::println!("{} SMP2P WLAN CRASH/FATAL BIT RAISED: {:#x}", TAG, ch.new);
                }
            }
        }

        if let Some(ch) = ipcrtr_ch.filter(|&c| mpss_glink.is_channel_open(c) && !mpss_glink.tx_busy()) {
            while let Some(Ok(n)) = router.next_ctrl(&mut scratch.qrtr_tx) {
                if mpss_glink.send(&mut mpss_link, ch, &scratch.qrtr_tx[..n]).is_err() { break; }
            }
        }

        // Kick off WLFW bringup once service 0x45 appears on QRTR, or advance FW_READY -> WLAN_CFG.
        if let (Some(ch), Some(svc)) = (ipcrtr_ch.filter(|&c| mpss_glink.is_channel_open(c) && !mpss_glink.tx_busy()), router.find_service(wlfw::SERVICE_ID)) {
            if wlfw_client.stage == WlfwStage::Init {
                if let Ok(qlen) = wlfw_client.build_ind_register(&mut scratch.qmi_buf) {
                    if let Ok(plen) = router.encode_data(wlfw_port, svc.node, svc.port, false, &scratch.qmi_buf[..qlen], &mut scratch.qrtr_tx) {
                        let _ = mpss_glink.send(&mut mpss_link, ch, &scratch.qrtr_tx[..plen]);
                        mind::println!("{} W6: WLFW AT NODE {} PORT {}; SENT IND_REGISTER", TAG, svc.node, svc.port);
                    }
                }
            } else if wlfw_client.stage == WlfwStage::WaitFwReady && wlfw_client.fw_ready_seen {
                if let Ok(qlen) = wlfw_client.build_wlan_cfg("MIND-WCN3990", ce::WCN3990_PIPES, ce::WCN3990_SVC_MAP, &mut scratch.qmi_buf) {
                    if let Ok(plen) = router.encode_data(wlfw_port, svc.node, svc.port, false, &scratch.qmi_buf[..qlen], &mut scratch.qrtr_tx) {
                        let _ = mpss_glink.send(&mut mpss_link, ch, &scratch.qrtr_tx[..plen]);
                        mind::println!("{} W6: FW_READY RECEIVED; SENT WLAN_CFG", TAG);
                    }
                }
            }
        }

        match mpss_glink.poll_one(&mut mpss_link) {
            Ok(Some(GlinkEvent::VersionReady { .. })) => {
                if let Ok(ch) = mpss_glink.open_channel(&mut mpss_link, b"IPCRTR") {
                    ipcrtr_ch = Some(ch);
                }
            }
            Ok(Some(GlinkEvent::ChannelOpened { lcid })) if Some(lcid) == ipcrtr_ch => {
                let _ = mpss_glink.offer_intents(&mut mpss_link, lcid, JR510_IPCRTR_INTENTS);
                router.queue_hello();
                mind::println!("{} W5: GLINK IPCRTR OPEN; QRTR HELLO QUEUED", TAG);
            }
            Ok(Some(GlinkEvent::Data { lcid, len })) if Some(lcid) == ipcrtr_ch => {
                let copy_len = len.min(scratch.rx_copy.len());
                scratch.rx_copy[..copy_len].copy_from_slice(&mpss_glink.last_rx()[..copy_len]);
                if let Ok(RxEvent::Data { src_node, src_port, dst_port, payload, .. }) = router.on_rx(&scratch.rx_copy[..copy_len]) {
                    if dst_port == servloc::DEFAULT_PORT {
                        if let Ok(rlen) = servloc.handle(payload, &mut scratch.qmi_buf) {
                            if let Ok(plen) = router.encode_data(dst_port, src_node, src_port, false, &scratch.qmi_buf[..rlen], &mut scratch.qrtr_tx) {
                                let _ = mpss_glink.send(&mut mpss_link, lcid, &scratch.qrtr_tx[..plen]);
                            }
                        }
                    } else if dst_port == tftp::DEFAULT_PORT && has_vfs {
                        let local_node = router.local_node();
                        let _ = tftp_srv.handle_listen(
                            &mut store,
                            tftp::DEFAULT_PORT,
                            src_node,
                            src_port,
                            payload,
                            &mut scratch.tftp_buf,
                            || router.alloc_port(),
                            |sp, dn, dp, d| {
                                let hdr = qcom_ipc::qrtr::Header {
                                    version: qcom_ipc::qrtr::VERSION_1,
                                    pkt_type: qcom_ipc::qrtr::PKT_DATA,
                                    src_node: local_node,
                                    src_port: sp,
                                    confirm_rx: 0,
                                    size: d.len() as u32,
                                    dst_node: dn,
                                    dst_port: dp,
                                };
                                if let Ok(plen) = qcom_ipc::qrtr::encode_packet(&hdr, d, &mut scratch.qrtr_tx) {
                                    let _ = mpss_glink.send(&mut mpss_link, lcid, &scratch.qrtr_tx[..plen]);
                                }
                            },
                        );
                    } else if tftp_srv.has_session(dst_port) && has_vfs {
                        let _ = tftp_srv.handle_session(
                            &mut store,
                            dst_port,
                            src_node,
                            src_port,
                            payload,
                            &mut scratch.tftp_buf,
                            |sp, dn, dp, d| {
                                if let Ok(plen) = router.encode_data(sp, dn, dp, false, d, &mut scratch.qrtr_tx) {
                                    let _ = mpss_glink.send(&mut mpss_link, lcid, &scratch.qrtr_tx[..plen]);
                                }
                            },
                        );
                    } else if dst_port == wlfw_port {
                        let prev = wlfw_client.stage;
                        match wlfw_client.on_rx(payload) {
                            Ok(next) => {
                                if next != prev {
                                    mind::println!("{} W6: WLFW {:?} -> {:?}", TAG, prev, next);
                                }
                                if let Some(svc) = router.find_service(wlfw::SERVICE_ID) {
                                    let req_len = match next {
                                        WlfwStage::WaitMsaInfo => wlfw_client.build_msa_info(&mut scratch.qmi_buf).ok(),
                                        WlfwStage::WaitMsaReady => wlfw_client.build_msa_ready(&mut scratch.qmi_buf).ok(),
                                        WlfwStage::WaitCap => wlfw_client.build_cap(&mut scratch.qmi_buf).ok(),
                                        WlfwStage::NeedBdf if has_vfs => {
                                            if let Some(sz) = load_bdf(&mut store, &wlfw_client.cap, &mut scratch.bdf_buf) {
                                                bdf_len = sz;
                                                wlfw_client.build_bdf_segment(&scratch.bdf_buf[..bdf_len], &mut scratch.qmi_buf).ok()
                                            } else {
                                                mind::println!("{} W6: BDF FILE MISSING IN {}", TAG, FIRMWARE_VFS_PREFIX);
                                                None
                                            }
                                        }
                                        WlfwStage::WaitBdfSegment { next_offset, total_size, .. } if next_offset < total_size => {
                                            wlfw_client.build_bdf_segment(&scratch.bdf_buf[..bdf_len], &mut scratch.qmi_buf).ok()
                                        }
                                        WlfwStage::WaitWlanMode => wlfw_client.build_wlan_mode(wlfw::MODE_MISSION, &mut scratch.qmi_buf).ok(),
                                        WlfwStage::MissionReady => {
                                            mind::println!("{} W6: WCN3990 MISSION MODE READY (chip={:#x} board={:#x} fw={:#x})",
                                                TAG, wlfw_client.cap.chip_id, wlfw_client.cap.board_id, wlfw_client.cap.fw_version);
                                            None
                                        }
                                        _ => None,
                                    };
                                    if let Some(qlen) = req_len {
                                        if let Ok(plen) = router.encode_data(wlfw_port, svc.node, svc.port, false, &scratch.qmi_buf[..qlen], &mut scratch.qrtr_tx) {
                                            let _ = mpss_glink.send(&mut mpss_link, lcid, &scratch.qrtr_tx[..plen]);
                                        }
                                    }
                                }
                            }
                            Err(e) => mind::println!("{} W6: WLFW ERROR {:?}", TAG, e),
                        }
                    }
                }
            }
            _ => { mind::time::sleep(1); }
        }
    }
}
