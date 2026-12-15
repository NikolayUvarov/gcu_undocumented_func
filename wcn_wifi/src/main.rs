#![no_std]
#![no_main]
// Ring-3 Wi-Fi service for the POCO C40's integrated Qualcomm WCN3990 behind the JR510 modem (100005-MOB-0045).
// Init binds each MMIO slot to its node. Check the read-only node table and the capability shapes before W4.
// Drives W4 (RPM votes over glink-rpm), W5 (SMEM v12, GLINK-SMEM, SMP2P, QRTR, Service Locator, TFTP
// for wlanmdsp.mbn from SLOT_VFS), W6 (DMS and WLFW), and W7 through WMI READY. Nothing here has run on the phone yet (MC-12.1).
use core::mem::MaybeUninit;
use mind::abi::{BootInfo, CAP_KIND_DMA, CAP_KIND_ENDPOINT, SLOT_DEV0, SLOT_MEM, SLOT_VFS};
use mind::dev::{cap_info, Dma, Mmio};
use mind::fs::File;

pub use qcom_ipc;
use mind::{abi, nodes};

mod ce;
mod htc;
mod jr510;
mod modem_ram;
mod replies;
mod services;
mod startup;
mod wlfw;
mod wmi_htt;

use jr510::{
    APCS_BIT_MPSS_GLINK, APCS_BIT_MPSS_SMP2P,
    APCS_BIT_RPM_GLINK, APCS_IPC_REG_OFFSET, FIRMWARE_VFS_PREFIX, JR510_VOTES,
    SLOT_APCS, SLOT_RPM_RAM, SLOT_SMEM, SLOT_TCSR, TCSR_AP_PROC_ID, TCSR_SMEM_LOCK_OFFSET,
    WLAN_MSA_BASE, WLAN_MSA_SIZE,
};
use qcom_ipc::glink::{Error as GlinkError, Event as GlinkEvent, Glink, JR510_IPCRTR_INTENTS};
use qcom_ipc::glink_rpm;
use qcom_ipc::glink_smem;
use qcom_ipc::qrtr::RxEvent;
use qcom_ipc::rpm::{self, Request as RpmRequest};
use qcom_ipc::servloc::{self, ServLoc};
use qcom_ipc::shm::{Doorbell, Shared};
use qcom_ipc::smem::{Smem, TcsrMutex};
use qcom_ipc::smp2p::Smp2p;
use qcom_ipc::tftp::{self, FileStore, TftpServer};
use wlfw::{Stage as WlfwStage, WlfwClient};

const TAG: &str = "[WCN_WIFI]";
const MAX_BDF_SIZE: usize = 32 * 1024; // stock JR510 bdwlan.bin is 26328 bytes

/// Static scratch buffers in `.bss` so the ring-3 service stack stays small.
struct Scratch {
    startup: startup::Startup,
    mpss_glink: MaybeUninit<Glink<0x4400>>,
    replies: replies::Replies,
    wlfw_tx: [u8; 6464],
    rx_copy: [u8; 8256],
    qmi_buf: [u8; 6400],
    tftp_buf: [u8; 8200],
    bdf_buf: [u8; MAX_BDF_SIZE],
}

static mut SCRATCH: Scratch = Scratch {
    startup: startup::Startup::new(),
    mpss_glink: MaybeUninit::uninit(),
    replies: replies::Replies::EMPTY,
    wlfw_tx: [0; 6464],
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

impl ce::CeBus for MmioShared {
    fn read32(&self, at: usize) -> u32 { self.0.read32(at) }
    fn write32(&mut self, at: usize, value: u32) { self.0.write32(at, value) }
}

struct CeMemory(Dma);

impl startup::Pool for CeMemory {
    fn base(&self) -> u64 { self.0.physical(0) }
    fn len(&self) -> usize { self.0.len() }
    fn load(&self, offset: usize) -> u32 { self.0.read32(offset) }
    fn store(&mut self, offset: usize, value: u32) { self.0.write32(offset, value) }
    fn barrier(&self) {
        #[cfg(target_arch = "aarch64")]
        unsafe { core::arch::asm!("dmb osh", options(nostack, preserves_flags)) }
        #[cfg(not(target_arch = "aarch64"))]
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    }
}

struct CeDevice {
    io: MmioShared,
    memory: CeMemory,
}

impl CeDevice {
    fn open() -> Option<Self> {
        if cap_info(SLOT_DEV0) != (abi::CAP_KIND_MMIO, 0, jr510::ICNSS_CE_SIZE) ||
            cap_info(SLOT_MEM).0 != CAP_KIND_DMA { return None; }
        let io = Mmio::map(SLOT_DEV0).ok()?;
        if io.len() != jr510::ICNSS_CE_SIZE { return None; }
        let dma = Dma::map(SLOT_MEM).ok()?;
        Some(Self { io: MmioShared(io), memory: CeMemory(dma) })
    }
}

/// Read-only firmware file provider backed by MIND's `SLOT_VFS`.
struct VfsStore;
impl FileStore for VfsStore {
    fn size(&mut self, path: &str) -> Option<usize> { File::open(path).ok().map(|f| f.size()) }
    fn read_at(&mut self, path: &str, offset: usize, out: &mut [u8]) -> Option<usize> {
        File::open(path).ok()?.read_at(offset, out).ok()
    }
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
    mind::about!("wcn_wifi — POCO C40 (JR510) integrated WCN3990 Wi-Fi service (W4-W7: RPM, SMEM/GLINK/SMP2P, QRTR, ServLoc, TFTP, DMS, WLFW, HTC and WMI READY).\nRefuses to run unless lent the exact JR510 regions.");
    let survey = mind::process::args_str().split_whitespace().any(|arg| arg == "passive24");
    let compatible = mind::process::args_str().split_whitespace().find(|w| w.contains(',')).unwrap_or("");
    let table_slot = jr510::SLOT_NODE_TABLE;
    if !jr510::table_slot(cap_info(table_slot)) {
        mind::println!("{} NO READ-ONLY NODE TABLE: NOT DRIVEN", TAG);
        return;
    }
    let Ok(table) = mind::mem::Mapping::new(table_slot) else {
        mind::println!("{} NODE TABLE NOT MAPPED: NOT DRIVEN", TAG);
        return;
    };
    let has_ce = match jr510::verify_handoff(compatible, table.as_slice(), cap_info, |s| mind::mem::dma_physical(s).ok()) {
        Ok(value) => value,
        Err(e) => {
            mind::println!("{} JR510 HANDOFF REFUSED {:?}: NOT DRIVEN", TAG, e);
            return;
        }
    };
    let ram = match modem_ram::check(table.as_slice(), survey, cap_info, |s| mind::mem::dma_physical(s).ok()) {
        Ok(value) => value,
        Err(e) => {
            mind::println!("{} MODEM STORAGE REFUSED {:?}: NOT DRIVEN", TAG, e);
            return;
        }
    };
    drop(table);
    if survey && (!has_ce || cap_info(SLOT_MEM) != (CAP_KIND_DMA, 0, startup::SURVEY_POOL_SIZE)) {
        mind::println!("{} PASSIVE SURVEY REQUIRES CE AND PRIVATE DMA: NOT DRIVEN", TAG);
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
    let mut pages;
    let mut storage = if let Some(base) = ram {
        if !has_vfs {
            mind::println!("{} NO FIRMWARE SERVICE: NOT DRIVEN", TAG);
            return;
        }
        let (Ok(snapshot), Ok(dma), Some(private)) = (
            mind::mem::Mapping::new(modem_ram::SNAPSHOT),
            Dma::map(modem_ram::TRANSFER),
            mind::mem::Pages::new(modem_ram::PRIVATE_BYTES),
        ) else {
            mind::println!("{} MODEM RAM UNAVAILABLE: NOT DRIVEN", TAG);
            return;
        };
        if dma.physical(0) != base as u64 {
            mind::println!("{} MODEM DMA MOVED: NOT DRIVEN", TAG);
            return;
        }
        pages = private;
        let window = modem_ram::Transfer(CeMemory(dma));
        let Some(copy) = qcom_ipc::rmtfs::Storage::jr510_mpss(snapshot.as_slice(), pages.as_mut_slice(), window) else {
            mind::println!("{} MODEM RAM SHAPE REFUSED: NOT DRIVEN", TAG);
            return;
        };
        Some(copy)
    } else { None };
    let backing = storage.as_mut().map(|s| s as &mut dyn services::ModemStorage);
    let Ok(mut services) = services::Services::new(backing) else { return; };
    mind::println!("{} JR510 GRANTS VERIFIED (vfs={}, ce={}, storage={}); STARTING W4 RPM VOTES", TAG, has_vfs, has_ce, ram.is_some());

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
        }, &mut rpm_wire) else { mind::println!("{} W4: RPM ENCODE FAILED", TAG); return; };
        if let Err(e) = rpm_glink.send(&mut rpm_link, rpm_ch, &rpm_wire[..len]) {
            mind::println!("{} W4: RPM SEND FAILED {:?}", TAG, e);
            return;
        }
        let mut acked = false;
        for _ in 0..500 {
            if let Ok(Some(GlinkEvent::Data { lcid, .. })) = rpm_glink.poll_one(&mut rpm_link) {
                if lcid != rpm_ch { continue; }
                if let Ok(resp) = rpm::decode_response(rpm_glink.last_rx()) {
                    if resp.msg_id == msg_id {
                        if resp.is_ok() { acked = true; }
                        else { mind::println!("{} W4: VOTE '{}' REFUSED BY RPM", TAG, vote.label); return; }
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
    let started = mind::time::uptime_ms();
    let (fifos, out, input) = loop {
        match glink_smem::claim_jr510(&mut smem, &mut tcsr) {
            Ok(Some(items)) => break items,
            Ok(None) if mind::time::uptime_ms().wrapping_sub(started) < 2000 => { mind::time::sleep(10); }
            Ok(None) => {
                mind::println!("{} W5: MPSS SMEM NOT READY AFTER 2 S", TAG);
                return;
            }
            Err(e) => {
                mind::println!("{} W5: MPSS HANDOFF REFUSED {:?}, RESET REQUIRED", TAG, e);
                return;
            }
        }
    };
    let bell = MmioBell { apcs: &apcs_mmio, bit: APCS_BIT_MPSS_SMP2P };
    let Ok(mut smp) = Smp2p::jr510(&mut smem.shm, out, input, bell) else {
        mind::println!("{} W5: MPSS SMP2P SETUP FAILED, RESET REQUIRED", TAG);
        return;
    };

    // Single-threaded service owns SCRATCH exclusively for the rest of its lifetime.
    let scratch = unsafe { &mut *core::ptr::addr_of_mut!(SCRATCH) };
    let mpss_glink = scratch.mpss_glink.write(Glink::new(false));
    let mut mpss_link = glink_smem::open_link(smem.shm, fifos, MmioBell { apcs: &apcs_mmio, bit: APCS_BIT_MPSS_GLINK });
    if let Err(e) = mpss_glink.start(&mut mpss_link) {
        mind::println!("{} W5: MPSS GLINK FAILED {:?}, RESET REQUIRED", TAG, e);
        return;
    }

    let servloc = ServLoc::jr510();
    let mut tftp_srv = TftpServer::jr510(FIRMWARE_VFS_PREFIX);
    let mut store = VfsStore;

    let wlfw_port = services.router.alloc_port();
    let dms_port = services.router.alloc_port();
    let mut dms_peer = None;
    let mut mac_start = None;
    // Keep the granted memory mapped through failures until the modem can be reset.
    let mut ce_device: Option<core::mem::ManuallyDrop<CeDevice>> = None;
    let mut wlfw_client = WlfwClient::new(WLAN_MSA_BASE as u64, WLAN_MSA_SIZE as u32);
    let mut bdf_len = 0usize;
    let mut wlfw_len = 0;
    let mut wlfw_peer = None;
    let mut control = [0u8; 64];
    let mut control_len = 0;
    let mut ipcrtr_ch: Option<u16> = None;

    mind::println!("{} W5/W6: POLLING MPSS GLINK, QRTR, SERVLOC, TFTP AND WLFW", TAG);
    loop {
        smp.poll(&mut mpss_link.shm, &mut []);
        if smp.jr510_fatal() {
            mind::println!("{} W5: MPSS OR WLAN FATAL, RESET REQUIRED", TAG);
            return;
        }
        if scratch.startup.state == startup::State::Running {
            if let Some(dev) = ce_device.as_deref_mut() {
                match scratch.startup.poll(&mut dev.io, &mut dev.memory, mind::time::uptime_ms()) {
                    startup::State::Ready => {
                        mind::println!("{} W7: WMI READY, DMS MATCH, NO ASSOCIATION", TAG);
                        if survey {
                            if let Err(e) = scratch.startup.survey(&mut dev.io, &mut dev.memory, mind::time::uptime_ms()) {
                                mind::println!("{} W7: SURVEY REFUSED {:?}, RESET REQUIRED", TAG, e);
                            }
                        }
                    }
                    startup::State::SurveyDone => mind::println!("{} W7: PASSIVE SURVEY COMPLETE, {} BSS, NO ASSOCIATION",
                        TAG, scratch.startup.radio.heard().len()),
                    startup::State::Failed(e) => mind::println!("{} W7: CE STOPPED {:?}, RESET REQUIRED", TAG, e),
                    _ => {}
                }
            }
        }
        if wlfw_client.needs_dms() || matches!(wlfw_client.stage,
            WlfwStage::WaitDms | WlfwStage::NeedMac | WlfwStage::WaitMac) {
            let now = mind::time::uptime_ms();
            if now.wrapping_sub(*mac_start.get_or_insert(now)) > 10_000 {
                mind::println!("{} W6: WLAN ADDRESS TIMEOUT {:?}", TAG, wlfw_client.stage);
                return;
            }
        }
        if let Some(ch) = ipcrtr_ch.filter(|&c| mpss_glink.is_channel_open(c) && !mpss_glink.tx_busy()) {
            // A missing GLINK intent leaves the exact packet queued until the modem grants space.
            if control_len == 0 {
                if let Some(Ok(n)) = services.router.next_ctrl(&mut control) { control_len = n; }
            }
            if control_len != 0 {
                match mpss_glink.send(&mut mpss_link, ch, &control[..control_len]) {
                    Ok(()) => control_len = 0,
                    Err(GlinkError::NoRemoteIntent | GlinkError::TxBusy) => {}
                    Err(e) => { mind::println!("{} W5: QRTR CONTROL FAILED {:?}", TAG, e); return; }
                }
            } else if let Some(packet) = scratch.replies.front() {
                match mpss_glink.send(&mut mpss_link, ch, packet) {
                    Ok(()) => scratch.replies.sent(),
                    Err(GlinkError::NoRemoteIntent | GlinkError::TxBusy) => {}
                    Err(e) => { mind::println!("{} W5: QRTR REPLY FAILED {:?}", TAG, e); return; }
                }
            } else if let Some(svc) = services.router.lookup(wlfw::SERVICE_ID, Some(1), Some(0)) {
                if wlfw_peer.is_some_and(|old| old != svc) {
                    mind::println!("{} W6: WLFW SERVER CHANGED, STOPPING", TAG);
                    return;
                }
                if svc.node != 0 || svc.port == 0 || svc.port >= qcom_ipc::qrtr::PORT_CTRL { return; }
                wlfw_peer = Some(svc);
                if wlfw_client.needs_dms() || wlfw_client.stage == WlfwStage::WaitDms {
                    let server = services.router.lookup(wlfw::DMS_SERVICE_ID, Some(1), Some(0))
                        .filter(|s| s.node == 0 && s.port != 0 && s.port < qcom_ipc::qrtr::PORT_CTRL && s.port != svc.port);
                    if dms_peer.is_some() && dms_peer != server {
                        mind::println!("{} W6: DMS SERVER CHANGED", TAG);
                        return;
                    }
                    if let Some(peer) = server.filter(|_| wlfw_client.needs_dms() && wlfw_len == 0) {
                        let Ok(n) = wlfw_client.build_dms_request(&mut scratch.qmi_buf) else { return; };
                        let Ok(len) = services.router.encode_data(dms_port, peer.node, peer.port, false,
                            &scratch.qmi_buf[..n], &mut scratch.wlfw_tx) else { return; };
                        dms_peer = Some(peer);
                        wlfw_len = len;
                    }
                }
                if wlfw_len == 0 {
                    if wlfw_client.stage == WlfwStage::NeedBdf {
                        let Some(sz) = has_vfs.then(|| load_bdf(&mut store, &wlfw_client.cap, &mut scratch.bdf_buf)).flatten() else {
                            mind::println!("{} W6: NO READABLE BDF IN {}", TAG, FIRMWARE_VFS_PREFIX);
                            return;
                        };
                        bdf_len = sz;
                    }
                    match wlfw_client.next_request(&scratch.bdf_buf[..bdf_len], &mut scratch.qmi_buf) {
                        Ok(Some(n)) => {
                            let Ok(len) = services.router.encode_data(wlfw_port, svc.node, svc.port, false,
                                &scratch.qmi_buf[..n], &mut scratch.wlfw_tx) else {
                                mind::println!("{} W6: WLFW REQUEST TOO LARGE", TAG);
                                return;
                            };
                            wlfw_len = len;
                        }
                        Ok(None) => {}
                        Err(e) => { mind::println!("{} W6: WLFW BUILD FAILED {:?}", TAG, e); return; }
                    }
                }
                if wlfw_len != 0 {
                    match mpss_glink.send(&mut mpss_link, ch, &scratch.wlfw_tx[..wlfw_len]) {
                        Ok(()) => {
                            wlfw_len = 0;
                            mind::println!("{} W6: QMI SENT, STAGE {:?}", TAG, wlfw_client.stage);
                        }
                        Err(GlinkError::NoRemoteIntent | GlinkError::TxBusy) => {}
                        Err(e) => { mind::println!("{} W6: QMI SEND FAILED {:?}", TAG, e); return; }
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
                services.router.queue_hello();
                mind::println!("{} W5: GLINK IPCRTR OPEN; QRTR HELLO QUEUED", TAG);
            }
            Ok(Some(GlinkEvent::Data { lcid, len })) if Some(lcid) == ipcrtr_ch => {
                if len > scratch.rx_copy.len() { continue; }
                scratch.rx_copy[..len].copy_from_slice(&mpss_glink.last_rx()[..len]);
                let incoming = services.receive(&scratch.rx_copy[..len], &mut scratch.replies);
                if let Err(e) = incoming {
                    mind::println!("{} W5: QRTR STORAGE STOPPED {:?}", TAG, e);
                    return;
                }
                if let Ok(Some(RxEvent::Data { src_node, src_port, dst_port, payload, .. })) = incoming {
                    let mut overflow = false;
                    let mut reply = |sp, dn, dp, data: &[u8]| {
                        if scratch.replies.push(sp, dn, dp, data).is_err() { overflow = true; }
                    };
                    if dst_port == servloc::DEFAULT_PORT {
                        if let Ok(rlen) = servloc.handle(payload, &mut scratch.qmi_buf) {
                            reply(dst_port, src_node, src_port, &scratch.qmi_buf[..rlen]);
                        }
                    } else if dst_port == tftp::DEFAULT_PORT && has_vfs {
                        tftp_srv.handle_listen(&mut store, dst_port, src_node, src_port, payload,
                            &mut scratch.tftp_buf, || services.router.alloc_port(), reply);
                    } else if tftp_srv.has_session(dst_port) && has_vfs {
                        tftp_srv.handle_session(&mut store, dst_port, src_node, src_port, payload,
                            &mut scratch.tftp_buf, reply);
                    } else if dst_port == dms_port && wlfw_len == 0
                        && dms_peer.is_some_and(|peer| (peer.node, peer.port) == (src_node, src_port))
                        && services.router.lookup(wlfw::DMS_SERVICE_ID, Some(1), Some(0)) == dms_peer {
                        if let Err(e) = wlfw_client.on_dms_rx(payload) {
                            mind::println!("{} W6: DMS WLAN ADDRESS REFUSED {:?}", TAG, e);
                            return;
                        }
                        mind::println!("{} W6: DMS WLAN ADDRESS VALID", TAG);
                    } else if dst_port == wlfw_port && wlfw_len == 0
                        && wlfw_peer.is_some_and(|peer| (peer.node, peer.port) == (src_node, src_port)) {
                        let prev = wlfw_client.stage;
                        match wlfw_client.on_rx(payload) {
                            Ok(next) if prev != next => {
                                mind::println!("{} W6: WLFW {:?} -> {:?}", TAG, prev, next);
                                if next == WlfwStage::MissionReady {
                                    mind::println!("{} W6: WCN3990 MISSION MODE READY (chip={:#x} board={:#x} fw={:#x})",
                                        TAG, wlfw_client.cap.chip_id, wlfw_client.cap.board_id, wlfw_client.cap.fw_version);
                                    ce_device = CeDevice::open().map(core::mem::ManuallyDrop::new);
                                    if let (Some(dev), Some(mac)) = (ce_device.as_deref_mut(), wlfw_client.mission_address()) {
                                        if let Err(e) = scratch.startup.start(&mut dev.io, &mut dev.memory, mac, mind::time::uptime_ms()) {
                                            mind::println!("{} W7: CE START REFUSED {:?}", TAG, e);
                                        }
                                    } else {
                                        mind::println!("{} W7: NO CE OR PRIVATE DMA GRANT", TAG);
                                    }
                                }
                            }
                            Ok(_) => {}
                            Err(e) => { mind::println!("{} W6: WLFW ERROR {:?}", TAG, e); return; }
                        }
                    }
                    if overflow {
                        mind::println!("{} W5: QRTR RESPONSE QUEUE FULL OR OVERSIZED", TAG);
                        return;
                    }
                }
            }
            _ => { mind::time::sleep(1); }
        }
    }
}
