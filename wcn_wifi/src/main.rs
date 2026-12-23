#![no_std]
#![no_main]
// Ring-3 Wi-Fi service for the POCO C40's integrated Qualcomm WCN3990 behind the JR510 modem (100005-MOB-0045).
// Init binds each MMIO slot to its node. Check the read-only node table and the capability shapes before W4.
// Drives W4 (RPM votes over glink-rpm), W5 (SMEM v12, GLINK-SMEM, SMP2P, QRTR, Service Locator, TFTP
// for the verified DSP), W6 (DMS and WLFW), and W7. USB Live runs reached passive reception in ring 3.
use core::mem::MaybeUninit;
use mind::abi::{BootInfo, CAP_KIND_DMA, CAP_KIND_ENDPOINT, SLOT_DEV0, SLOT_MEM, SLOT_VFS};
use mind::dev::{cap_info, Dma, Mmio};
use mind::fs::File;

pub use qcom_ipc;
use mind::sha256;
use mind::{abi, nodes};

use wcn_wifi::{ce, wlfw};
mod firmware;
use wcn_wifi::htc;
mod jr510;
mod modem_ram;
mod power;
mod replies;
mod services;
mod startup;
mod survey;
mod station_events;
mod station_service;
use wcn_wifi::wmi_htt;

use jr510::{
    APCS_BIT_MPSS_GLINK, APCS_BIT_MPSS_SMP2P,
    APCS_BIT_RPM_GLINK, APCS_IPC_REG_OFFSET, FIRMWARE_VFS_PREFIX,
    SLOT_APCS, SLOT_RPM_RAM, SLOT_SMEM, SLOT_TCSR, TCSR_AP_PROC_ID, TCSR_SMEM_LOCK_OFFSET,
    WLAN_MSA_BASE, WLAN_MSA_SIZE,
};
use qcom_ipc::glink::{Error as GlinkError, Event as GlinkEvent, Glink, JR510_IPCRTR_INTENTS};
use qcom_ipc::glink_smem;
use qcom_ipc::qrtr::RxEvent;
use qcom_ipc::servloc::{self, ServLoc};
use qcom_ipc::shm::{Doorbell, Shared};
use qcom_ipc::smem::{Smem, TcsrMutex};
use qcom_ipc::smp2p::Smp2p;
use qcom_ipc::tftp::{self, TftpServer};
use wlfw::{Stage as WlfwStage, WlfwClient};

const TAG: &str = "[WCN_WIFI]";

/// Static scratch buffers in `.bss` so the ring-3 service stack stays small.
struct Scratch {
    station: station_service::Storage,
    startup: startup::Startup,
    mpss_glink: MaybeUninit<Glink<0x4400>>,
    replies: replies::Replies,
    wlfw_tx: [u8; 6464],
    rx_copy: [u8; 0x4400],
    qmi_buf: [u8; 6400],
    tftp_buf: [u8; 8200],
}

static mut SCRATCH: Scratch = Scratch {
    station: station_service::Storage::new(),
    startup: startup::Startup::new(),
    mpss_glink: MaybeUninit::uninit(),
    replies: replies::Replies::EMPTY,
    wlfw_tx: [0; 6464],
    rx_copy: [0; 0x4400],
    qmi_buf: [0; 6400],
    tftp_buf: [0; 8200],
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

fn read_firmware(path: &str, out: &mut [u8]) -> Result<(), firmware::Error> {
    use firmware::Error;
    mind::idl::wire::with_timeout(2_000, || {
        let mut file = File::open(path).map_err(|_| Error::Open)?;
        if file.size() != out.len() { return Err(Error::Size); }
        let start = mind::time::uptime_ms();
        for chunk in out.chunks_mut(mind::fs::CHUNK) {
            if mind::time::uptime_ms().wrapping_sub(start) >= 10_000 ||
                file.read(chunk).map_err(|_| Error::Read)? != chunk.len() { return Err(Error::Read); }
        }
        Ok(())
    })
}

fn comparison_status(timeout: u32) -> Option<bool> {
    let read = mind::ipc::Endpoint(abi::SLOT_UPDATE_READ);
    let s = mind::idl::wire::with_timeout(timeout, || mind::idl::update::status(read)).ok()?;
    startup::comparison_record(s.trial, s.slot, s.recorded, s.running, s.confirmed, s.staged, s.failure.as_str())
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!("wcn_wifi — POCO C40 (JR510) integrated WCN3990 Wi-Fi service (W4-W7: RPM, SMEM/GLINK/SMP2P, QRTR, ServLoc, TFTP, DMS, WLFW, HTC and WMI READY).\nRefuses to run unless lent the exact JR510 regions.");
    let Some(mode) = startup::mode(mind::process::args_str()) else {
        mind::println!("{} INVALID SURVEY MODE", TAG);
        return;
    };
    let station_build = option_env!("MIND_POCO_WCN_STATION") == Some("1");
    if station_build && (mode != startup::Mode::Station || option_env!("MIND_POCO_RATE_PROBE").is_some()
        || option_env!("MIND_POCO_SCAN_BENCH").is_some() || option_env!("MIND_POCO_UZ_TRIAL").is_some()) {
        mind::println!("{} STATION BUILD REFUSES BENCH MODES", TAG);
        return;
    }
    const PANEL: startup::PanelStop = startup::panel_stop(option_env!("MIND_POCO_RATE_PROBE"));
    const BEFORE_QRTR: bool = matches!(PANEL, startup::PanelStop::Link);
    const HELLO_ONLY: bool = matches!(PANEL, startup::PanelStop::Hello);
    const ANNOUNCE_ONLY: bool = matches!(PANEL, startup::PanelStop::Announce);
    const AFTER_OPEN: bool = matches!(PANEL, startup::PanelStop::AfterOpen);
    const ONE_OPEN: bool = AFTER_OPEN || matches!(PANEL, startup::PanelStop::StorageOpen);
    const AFTER_LOCATOR: bool = ONE_OPEN || matches!(PANEL, startup::PanelStop::AfterLocator | startup::PanelStop::StoragePause);
    const ONE_LOCATOR: bool = AFTER_LOCATOR || matches!(PANEL, startup::PanelStop::Locator);
    const IO_LIMIT: u8 = match PANEL { startup::PanelStop::Io(n) => n, _ => 0 };
    const BEFORE_IO: bool = IO_LIMIT != 0 || matches!(PANEL, startup::PanelStop::BeforeIo);
    const BEFORE_TFTP: bool = BEFORE_IO || matches!(PANEL, startup::PanelStop::BeforeTftp);
    const TRACE_SERVICES: bool = BEFORE_TFTP || matches!(PANEL, startup::PanelStop::Discovery);
    const BEFORE_WLFW: bool = ONE_LOCATOR || BEFORE_QRTR || HELLO_ONLY || ANNOUNCE_ONLY || TRACE_SERVICES;
    let rpm_only = matches!(PANEL, startup::PanelStop::Power);
    let panel_trial = rpm_only || BEFORE_WLFW;
    if matches!(PANEL, startup::PanelStop::Invalid) || panel_trial && !startup::panel_allowed(
        mode, info.boot_slot.slot == abi::BOOT_SLOT_B, info.boot_slot.trial,
        option_env!("MIND_POCO_SCAN_BENCH"), option_env!("MIND_POCO_USB_NET"),
        option_env!("MIND_POCO_WCN_STATION").is_some() || option_env!("MIND_POCO_UZ_TRIAL").is_some()
            || option_env!("MIND_POCO_B54_UNIT").is_some(),
    ) { return; }
    let keep_display = match option_env!("MIND_POCO_DSI_VOTE") {
        None => false,
        Some("frost-dsi") if station_build && option_env!("MIND_POCO_B54_UNIT").is_some()
            && option_env!("MIND_POCO_USB_NET") == Some("1")
            && option_env!("MIND_POCO_PLL_OBSERVER") == Some("frost-ldo") => true,
        _ => return,
    };
    let compare = mode == startup::Mode::Compare;
    let selected = option_env!("MIND_POCO_SCAN_BENCH") == Some("sd-compare8")
        && option_env!("MIND_POCO_UZ_TRIAL") == Some("B54") && option_env!("MIND_POCO_USB_NET") == Some("1")
        && option_env!("MIND_POCO_WCN_STATION").is_none() && option_env!("MIND_POCO_RATE_PROBE").is_none();
    if compare != selected || compare && (info.boot_slot.slot != abi::BOOT_SLOT_B || info.boot_slot.trial != 1
        || cap_info(abi::SLOT_UPDATE_READ).0 != CAP_KIND_ENDPOINT) { return; }
    let station = mode == startup::Mode::Station;
    if station != (cap_info(abi::SLOT_SERVICE).0 == CAP_KIND_ENDPOINT) {
        mind::println!("{} STATION ENDPOINT AND MODE DIFFER", TAG);
        return;
    }
    let survey = mode != startup::Mode::Ready;
    let mut completed = 0;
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
    let staged = cap_info(firmware::INPUT);
    let private = staged == (abi::CAP_KIND_MEMORY, abi::CAP_READ as usize, firmware::STAGED);
    if station && !private { return; }
    if staged.0 != abi::CAP_KIND_NONE && (!private || has_vfs || !survey || ram.is_none()) {
        mind::println!("{} AMBIGUOUS OR INVALID RADIO INPUT: NOT DRIVEN", TAG);
        return;
    }
    let has_firmware = has_vfs || private;
    let mut cache;
    let mut store = if has_firmware {
        let Some(buf) = mind::mem::Pages::new(firmware::BYTES) else {
            mind::println!("{} NO PRIVATE FIRMWARE PAGES: NOT DRIVEN", TAG);
            return;
        };
        cache = buf;
        let checked = if private {
            let Ok(data) = mind::mem::Mapping::new(firmware::INPUT) else {
                mind::println!("{} CANNOT MAP RADIO INPUT: NOT DRIVEN", TAG);
                return;
            };
            firmware::Store::load(cache.as_mut_slice(), |path, out| firmware::staged(data.as_slice(), path, out))
        } else { firmware::Store::load(cache.as_mut_slice(), read_firmware) };
        match checked {
            Ok(store) => store,
            Err((path, e)) => {
                mind::println!("{} FIRMWARE {} {:?}: NOT DRIVEN", TAG, path, e);
                return;
            }
        }
    } else { firmware::Store::default() };
    let mut pages;
    let mut storage = if let Some(base) = ram {
        if !has_firmware {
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
    // MPSS needs the early GLINK exchange even when the updater is still retaining the release.
    if (compare || panel_trial) && !private { return; }
    if let Some(ms) = startup::panel_observation_ms(mode, private) {
        let start = mind::time::uptime_ms();
        mind::println!("{} W4: PANEL CHECK BEFORE RPM, WAIT {} MS", TAG, ms);
        mind::time::sleep(ms);
        mind::println!("{} W4: PANEL CHECK ELAPSED {} MS", TAG, mind::time::uptime_ms().wrapping_sub(start));
    }
    mind::println!("{} JR510 GRANTS VERIFIED (vfs={}, ce={}, storage={}); STARTING W4 RPM VOTES", TAG, has_vfs, has_ce, ram.is_some());

    let bell = MmioBell { apcs: &apcs_mmio, bit: APCS_BIT_RPM_GLINK };
    match power::start(MmioShared(rpm_ram), bell, keep_display, || { mind::time::sleep(1); }) {
        Ok(n) => mind::println!("{} W4: ALL {} JR510 RPM VOTES ACKNOWLEDGED", TAG, n),
        Err(e) => {
            mind::println!("{} W4: RPM STOPPED {:?}, RESET REQUIRED", TAG, e);
            return;
        }
    }

    if keep_display { mind::println!("{} W4: FROST L12 L18 ACTIVE ENABLE ACK", TAG); }
    // An isolated trial stops at the acknowledged power votes. No access to modem GLINK or the CE.
    if rpm_only {
        mind::println!("{} W4: PANEL RPM ONLY, NO W5 OR RADIO", TAG);
        return;
    }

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
    let mpss_glink = scratch.mpss_glink.write(Glink::jr510_mpss());
    let mut mpss_link = glink_smem::open_link(smem.shm, fifos, MmioBell { apcs: &apcs_mmio, bit: APCS_BIT_MPSS_GLINK });
    if let Err(e) = mpss_glink.start(&mut mpss_link) {
        mind::println!("{} W5: MPSS GLINK FAILED {:?}, RESET REQUIRED", TAG, e);
        return;
    }

    let servloc = ServLoc::jr510();
    let mut tftp_srv = TftpServer::jr510(FIRMWARE_VFS_PREFIX);

    let wlfw_port = services.router.alloc_port();
    let dms_port = services.router.alloc_port();
    let mut dms_peer = None;
    // Keep the granted memory mapped through failures until the modem can be reset.
    let mut ce_device: Option<core::mem::ManuallyDrop<CeDevice>> = None;
    let mut wlfw_client = WlfwClient::new(WLAN_MSA_BASE as u64, WLAN_MSA_SIZE as u32);
    let mut wlfw_len = 0;
    let mut wlfw_peer = None;
    let mut control = [0u8; 64];
    let mut control_len = 0;
    let mut hello = startup::PanelHello::default();
    let mut announced = 0u32;
    let mut open_sent = false;
    let mut locator_sent = false;
    let mut locator_ack = false;
    let mut trace = services::DiscoveryTrace::default();
    let mut io_trial = services::PanelIo::new(IO_LIMIT);
    let mut ipcrtr_ch: Option<u16> = None;
    let mut mac_rx = 0u32;
    let mut mac_wlfw = 0u32;
    let mut boot = wlfw::BootTimer::new(mind::time::uptime_ms());

    if ONE_LOCATOR {
        mind::println!("{} W5: PANEL WAITING FOR ONE LOCATOR", TAG);
    } else if ANNOUNCE_ONLY {
        mind::println!("{} W5: PANEL WAITING FOR FIRST MODEM REQUEST", TAG);
    } else if HELLO_ONLY {
        mind::println!("{} W5: PANEL WAITING FOR QRTR HELLO ONLY", TAG);
    } else if BEFORE_QRTR {
        mind::println!("{} W5: PANEL WAITING FOR GLINK ONLY", TAG);
    } else {
        mind::println!("{} W5/W6: POLLING MPSS GLINK, QRTR, SERVLOC, TFTP AND WLFW", TAG);
    }
    let paired = core::cell::Cell::new(false);
    let mut modem = |running: bool, launch: &mut Option<[u8; 6]>| -> bool {
        smp.poll(&mut mpss_link.shm, &mut []);
        if smp.jr510_fatal() {
            mind::println!("{} W5: MPSS OR WLAN FATAL, RESET REQUIRED", TAG);
            return false;
        }
        if boot.expired(wlfw_client.stage, wlfw_client.needs_dms(), mind::time::uptime_ms()) {
            if wlfw_client.stage == WlfwStage::WaitMac {
                mind::println!("{} W6: MAC QUEUED={} TX_BUSY={} IPCRTR_RX={} WLFW_RX={} PEER_MATCH={}", TAG,
                    wlfw_len != 0, mpss_glink.tx_busy(), mac_rx, mac_wlfw,
                    wlfw_peer.is_some() && services.router.lookup(wlfw::SERVICE_ID, Some(1), Some(0)) == wlfw_peer);
            }
            mind::println!("{} W5/W6: MODEM START TIMEOUT (GLINK={} QRTR={} WLFW={:?}), RESET REQUIRED",
                TAG, ipcrtr_ch.is_some_and(|ch| mpss_glink.is_channel_open(ch)),
                services.router.remote_node() == Some(0), wlfw_client.stage);
            return false;
        }
        if let Some(writes) = if IO_LIMIT != 0 { io_trial.result() } else { None } {
            // Drain the accepted reply without polling another receive packet.
            match mpss_glink.flush_tx(&mut mpss_link) {
                Ok(false) => { mind::time::sleep(1); return true; }
                Err(_) => { mind::println!("{} W5: PANEL IO DRAIN FAILED", TAG); return false; }
                Ok(true) => {}
            }
            if IO_LIMIT == 1 {
                mind::println!("{} W5: PANEL ONE IO SENT, RAM WRITE={}, NO FURTHER DISPATCH", TAG, writes != 0);
            } else {
                mind::println!("{} W5: PANEL IO SENT={}, RAM WRITE MASK={}, NO FURTHER DISPATCH", TAG, IO_LIMIT, writes);
            }
            return false;
        }
        if ONE_OPEN && !AFTER_OPEN && open_sent && !mpss_glink.tx_busy() {
            mind::println!("{} W5: PANEL STORAGE OPEN SENT, NO ALLOC OR IO", TAG);
            return false;
        }
        if ONE_LOCATOR && !AFTER_LOCATOR && locator_sent && !mpss_glink.tx_busy() {
            mind::println!("{} W5: PANEL ONE LOCATOR REPLY QUEUED, RESUME {}, NO FILES", TAG, locator_ack);
            return false;
        }
        if HELLO_ONLY && hello.complete(mpss_glink.tx_busy()) {
            mind::println!("{} W5: PANEL QRTR HELLO BOTH WAYS, NO SERVICES OR RADIO", TAG);
            return false;
        }
        if let Some(ch) = ipcrtr_ch.filter(|&c| !BEFORE_QRTR && mpss_glink.is_channel_open(c) && !mpss_glink.tx_busy()) {
            // A missing GLINK intent leaves the exact packet queued until the modem grants space.
            if control_len == 0 {
                if let Some(Ok(n)) = services.router.next_ctrl(&mut control) { control_len = n; }
            }
            if control_len != 0 {
                match mpss_glink.send(&mut mpss_link, ch, &control[..control_len]) {
                    Ok(()) => {
                        if HELLO_ONLY { hello.sent(); }
                        if (ANNOUNCE_ONLY || ONE_LOCATOR) && qcom_ipc::qrtr::decode_packet(&control[..control_len])
                            .is_ok_and(|(h, _)| h.pkt_type == qcom_ipc::qrtr::PKT_NEW_SERVER) {
                            announced = announced.saturating_add(1);
                        }
                        control_len = 0;
                    }
                    Err(GlinkError::NoRemoteIntent | GlinkError::TxBusy) => {}
                    Err(e) => { mind::println!("{} W5: QRTR CONTROL FAILED {:?}", TAG, e); return false; }
                }
            } else if HELLO_ONLY || ANNOUNCE_ONLY {
                // These probes only send control packets.
            } else if let Some(packet) = scratch.replies.front() {
                match mpss_glink.send(&mut mpss_link, ch, packet) {
                    Ok(()) => {
                        if TRACE_SERVICES { trace.submitted(packet); }
                        scratch.replies.sent();
                        if IO_LIMIT != 0 && io_trial.pending() {
                            io_trial.submitted();
                            return true;
                        }
                        if ONE_LOCATOR {
                            if ONE_OPEN && locator_sent {
                                open_sent = true;
                                if AFTER_OPEN { mind::println!("{} W5: PANEL OPEN SUBMITTED, WAIT FOR NEXT", TAG); }
                                return true;
                            }
                            locator_sent = true;
                            if AFTER_LOCATOR { mind::println!("{} W5: PANEL LOCATOR SENT, RESUME {}, WAIT FOR NEXT", TAG, locator_ack); }
                            return true;
                        }
                    }
                    Err(GlinkError::NoRemoteIntent | GlinkError::TxBusy) => {}
                    Err(e) => { mind::println!("{} W5: QRTR REPLY FAILED {:?}", TAG, e); return false; }
                }
            } else if ONE_LOCATOR {
                // Wait only for a locator request, even if the modem advertises WLFW first.
            } else if let Some(svc) = services.router.lookup(wlfw::SERVICE_ID, Some(1), Some(0)) {
                if wlfw_peer.is_some_and(|old| old != svc) {
                    mind::println!("{} W6: WLFW SERVER CHANGED, STOPPING", TAG);
                    return false;
                }
                if svc.node != 0 || svc.port == 0 || svc.port >= qcom_ipc::qrtr::PORT_CTRL { return false; }
                // End the paired panel observation before the first WLAN firmware request.
                if BEFORE_TFTP {
                    mind::println!("{} W5: PANEL WLFW BEFORE {}, INCONCLUSIVE", TAG, if BEFORE_IO { "IO" } else { "TFTP" });
                    return false;
                }
                if BEFORE_WLFW {
                    mind::println!("{} W5: PANEL WLFW DISCOVERED, NO WLFW REQUEST OR RADIO", TAG);
                    return false;
                }
                wlfw_peer = Some(svc);
                if wlfw_client.needs_dms() || wlfw_client.stage == WlfwStage::WaitDms {
                    let server = services.router.lookup(wlfw::DMS_SERVICE_ID, Some(1), Some(0))
                        .filter(|s| s.node == 0 && s.port != 0 && s.port < qcom_ipc::qrtr::PORT_CTRL && s.port != svc.port);
                    if dms_peer.is_some() && dms_peer != server {
                        mind::println!("{} W6: DMS SERVER CHANGED", TAG);
                        return false;
                    }
                    if let Some(peer) = server.filter(|_| wlfw_client.needs_dms() && wlfw_len == 0) {
                        let Ok(n) = wlfw_client.build_dms_request(&mut scratch.qmi_buf) else { return false; };
                        let Ok(len) = services.router.encode_data(dms_port, peer.node, peer.port, false,
                            &scratch.qmi_buf[..n], &mut scratch.wlfw_tx) else { return false; };
                        dms_peer = Some(peer);
                        wlfw_len = len;
                    }
                }
                if wlfw_len == 0 {
                    if wlfw_client.stage == WlfwStage::NeedBdf &&
                        (store.board().is_empty() || !wlfw_client.cap.frost_board()) {
                        mind::println!("{} W6: NO VERIFIED BDF FOR THIS TARGET", TAG);
                        return false;
                    }
                    match wlfw_client.next_request(store.board(), &mut scratch.qmi_buf) {
                        Ok(Some(n)) => {
                            let Ok(len) = services.router.encode_data(wlfw_port, svc.node, svc.port, false,
                                &scratch.qmi_buf[..n], &mut scratch.wlfw_tx) else {
                                mind::println!("{} W6: WLFW REQUEST TOO LARGE", TAG);
                                return false;
                            };
                            wlfw_len = len;
                        }
                        Ok(None) => {}
                        Err(e) => { mind::println!("{} W6: WLFW BUILD FAILED {:?}", TAG, e); return false; }
                    }
                }
                if wlfw_len != 0 {
                    match mpss_glink.send(&mut mpss_link, ch, &scratch.wlfw_tx[..wlfw_len]) {
                        Ok(()) => {
                            wlfw_len = 0;
                            mind::println!("{} W6: QMI SENT, STAGE {:?}", TAG, wlfw_client.stage);
                        }
                        Err(GlinkError::NoRemoteIntent | GlinkError::TxBusy) => {}
                        Err(e) => { mind::println!("{} W6: QMI SEND FAILED {:?}", TAG, e); return false; }
                    }
                }
            }
        }

        match mpss_glink.poll_one(&mut mpss_link) {
            Ok(Some(GlinkEvent::VersionReady { .. })) => {
                match mpss_glink.open_channel(&mut mpss_link, b"IPCRTR") {
                    Ok(ch) => ipcrtr_ch = Some(ch),
                    Err(e) => { mind::println!("{} W5: IPCRTR OPEN FAILED {:?}", TAG, e); return false; }
                }
            }
            Ok(Some(GlinkEvent::ChannelOpened { lcid })) if Some(lcid) == ipcrtr_ch => {
                // Both ends have opened IPCRTR. Do not grant a receive buffer or queue HELLO.
                if BEFORE_QRTR {
                    mind::println!("{} W5: PANEL IPCRTR OPEN, NO QRTR OR RADIO", TAG);
                    return false;
                }
                if let Err(e) = mpss_glink.offer_intents(&mut mpss_link, lcid, JR510_IPCRTR_INTENTS) {
                    mind::println!("{} W5: IPCRTR RX BUFFERS FAILED {:?}", TAG, e);
                    return false;
                }
                services.router.queue_hello();
                mind::println!("{} W5: GLINK IPCRTR OPEN; QRTR HELLO QUEUED", TAG);
            }
            Err(e) => { mind::println!("{} W5: MPSS GLINK ERROR {:?}, RESET REQUIRED", TAG, e); return false; }
            Ok(Some(GlinkEvent::ChannelClosed { .. })) => {
                mind::println!("{} W5: MODEM CHANNEL CLOSED, RESET REQUIRED", TAG);
                return false;
            }
            Ok(Some(GlinkEvent::Data { lcid, len })) if !BEFORE_QRTR && Some(lcid) == ipcrtr_ch => {
                if wlfw_client.stage == WlfwStage::WaitMac { mac_rx = mac_rx.saturating_add(1); }
                if len > scratch.rx_copy.len() { mind::println!("{} W5: IPCRTR PACKET TOO LARGE", TAG); return false; }
                scratch.rx_copy[..len].copy_from_slice(&mpss_glink.last_rx()[..len]);
                if IO_LIMIT != 0 && io_trial.pending() {
                    mind::println!("{} W5: PANEL DATA BEFORE IO SUBMISSION, INCONCLUSIVE", TAG);
                    return false;
                }
                if HELLO_ONLY {
                    // Router::on_rx would immediately announce every registered service.
                    if !hello.receive(&scratch.rx_copy[..len]) {
                        mind::println!("{} W5: PANEL EXPECTED MODEM QRTR HELLO, STOPPING", TAG);
                        return false;
                    }
                    return true;
                }
                if ONE_LOCATOR {
                    let packet = &scratch.rx_copy[..len];
                    if AFTER_LOCATOR && locator_sent {
                        if AFTER_OPEN && open_sent {
                            match services.after_open(packet, mpss_glink.tx_busy(), &scratch.replies) {
                                Ok(None) => return true,
                                Ok(Some(kind)) => mind::println!("{} W5: PANEL AFTER OPEN {:?}, NO DISPATCH", TAG, kind),
                                Err(()) => mind::println!("{} W5: PANEL AFTER OPEN INCONCLUSIVE", TAG),
                            }
                            return false;
                        }
                        if ONE_OPEN {
                            match services.one_storage_open(packet, mpss_glink.tx_busy(), &mut scratch.replies) {
                                Ok(false) => return true,
                                Ok(true) => {
                                    mind::println!("{} W5: PANEL STORAGE OPEN QUEUED", TAG);
                                    return true;
                                }
                                Err(()) => mind::println!("{} W5: PANEL STORAGE OPEN INCONCLUSIVE", TAG),
                            }
                            return false;
                        }
                        if let Some(ms) = startup::storage_pause_ms(PANEL) {
                            match services.storage_envelope(packet, mpss_glink.tx_busy()) {
                                Ok(None) => return true,
                                Ok(Some(id)) => {
                                    let start = mind::time::uptime_ms();
                                    mind::println!("{} W5: PANEL STORAGE REQUEST {}, NO REPLY, PAUSE {} MS", TAG, id, ms);
                                    mind::time::sleep(ms);
                                    let elapsed = mind::time::uptime_ms().saturating_sub(start);
                                    mind::println!("{} W5: PANEL STORAGE STOP AFTER {} MS, NO DISPATCH", TAG, elapsed);
                                }
                                Err(()) => mind::println!("{} W5: PANEL STORAGE TIMING INCONCLUSIVE", TAG),
                            }
                            return false;
                        }
                        match services.after_locator(packet, mpss_glink.tx_busy()) {
                            Ok(None) => return true,
                            Ok(Some(kind)) => mind::println!("{} W5: PANEL AFTER LOCATOR {:?}, NO SECOND REPLY", TAG, kind),
                            Err(()) => mind::println!("{} W5: PANEL AFTER LOCATOR INCONCLUSIVE", TAG),
                        }
                        return false;
                    }
                    let Ok((hdr, _)) = qcom_ipc::qrtr::decode_packet(packet) else { return false; };
                    if hdr.pkt_type != qcom_ipc::qrtr::PKT_DATA {
                        return matches!(services.first_request(packet), Ok(None));
                    }
                    if !locator_sent && announced != 0 {
                        if let Ok(ack) = services.one_locator(packet, &mut scratch.replies, &mut scratch.qmi_buf) {
                            locator_ack = ack;
                            return true;
                        }
                    }
                    mind::println!("{} W5: PANEL LOCATOR CHECK INCONCLUSIVE", TAG);
                    return false;
                }
                if ANNOUNCE_ONLY {
                    match services.first_request(&scratch.rx_copy[..len]) {
                        Ok(None) => return true,
                        Ok(Some(kind)) if announced != 0 && !mpss_glink.tx_busy() => {
                            mind::println!("{} W5: PANEL FIRST REQUEST {:?}, {} ANNOUNCEMENTS, NO REPLY", TAG, kind, announced);
                        }
                        _ => mind::println!("{} W5: PANEL REQUEST CHECK INCONCLUSIVE", TAG),
                    }
                    return false;
                }
                if BEFORE_TFTP {
                    let frame = &scratch.rx_copy[..len];
                    let stop = if BEFORE_IO { services.before_io(frame) } else { services.before_tftp(frame) };
                    match stop {
                        Ok(false) => {}
                        Ok(true) if IO_LIMIT != 0 => {
                            match services.panel_io(&mut io_trial, frame, mpss_glink.tx_busy(), &mut scratch.replies) {
                                Ok(_) => return true,
                                Err(()) => {
                                    mind::println!("{} W5: PANEL IO REFUSED, INCONCLUSIVE", TAG);
                                    return false;
                                }
                            }
                        }
                        result => {
                            if BEFORE_IO && result == Ok(true) {
                                mind::println!("{} W5: PANEL FIRST IO, NO DISPATCH, QUEUED={} BUSY={}", TAG,
                                    scratch.replies.front().is_some(), mpss_glink.tx_busy());
                            } else if BEFORE_IO {
                                mind::println!("{} W5: PANEL IO CHECK INCONCLUSIVE", TAG);
                            } else if result == Ok(true) {
                                mind::println!("{} W5: PANEL FIRST TFTP, NO DISPATCH, QUEUED={} BUSY={}", TAG,
                                    scratch.replies.front().is_some(), mpss_glink.tx_busy());
                            } else {
                                mind::println!("{} W5: PANEL TFTP CHECK INCONCLUSIVE", TAG);
                            }
                            return false;
                        }
                    }
                }
                let incoming = services.receive(&scratch.rx_copy[..len], &mut scratch.replies);
                if let Err(e) = incoming {
                    mind::println!("{} W5: QRTR STORAGE STOPPED {:?}", TAG, e);
                    return false;
                }
                if let Ok(Some(RxEvent::Data { src_node, src_port, dst_port, payload, .. })) = incoming {
                    if wlfw_client.stage == WlfwStage::WaitMac && dst_port == wlfw_port {
                        mac_wlfw = mac_wlfw.saturating_add(1);
                    }
                    let mut overflow = false;
                    let mut reply = |sp, dn, dp, data: &[u8]| {
                        if scratch.replies.push(sp, dn, dp, data).is_err() { overflow = true; }
                    };
                    if dst_port == servloc::DEFAULT_PORT {
                        if let Ok(rlen) = servloc.handle(payload, &mut scratch.qmi_buf) {
                            reply(dst_port, src_node, src_port, &scratch.qmi_buf[..rlen]);
                        }
                    } else if !BEFORE_TFTP && dst_port == tftp::DEFAULT_PORT && has_firmware {
                        tftp_srv.handle_listen(&mut store, dst_port, src_node, src_port, payload,
                            &mut scratch.tftp_buf, || services.router.alloc_port(), reply);
                    } else if !BEFORE_TFTP && tftp_srv.has_session(dst_port) && has_firmware {
                        tftp_srv.handle_session(&mut store, dst_port, src_node, src_port, payload,
                            &mut scratch.tftp_buf, reply);
                    } else if !BEFORE_WLFW && dst_port == dms_port && wlfw_len == 0
                        && dms_peer.is_some_and(|peer| (peer.node, peer.port) == (src_node, src_port))
                        && services.router.lookup(wlfw::DMS_SERVICE_ID, Some(1), Some(0)) == dms_peer {
                        if let Err(e) = wlfw_client.on_dms_rx(payload) {
                            mind::println!("{} W6: DMS WLAN ADDRESS REFUSED {:?}", TAG, e);
                            return false;
                        }
                        mind::println!("{} W6: DMS WLAN ADDRESS VALID", TAG);
                    } else if !BEFORE_WLFW && dst_port == wlfw_port && wlfw_len == 0
                        && wlfw_peer.is_some_and(|peer| (peer.node, peer.port) == (src_node, src_port)) {
                        let prev = wlfw_client.stage;
                        match wlfw_client.on_rx(payload) {
                            Ok(next) if prev != next => {
                                mind::println!("{} W6: WLFW {:?} -> {:?}", TAG, prev, next);
                                if next == WlfwStage::MissionReady {
                                    mind::println!("{} W6: WCN3990 MISSION MODE READY (chip={:#x} board={:#x} fw={:#x})",
                                        TAG, wlfw_client.cap.chip_id, wlfw_client.cap.board_id, wlfw_client.cap.fw_version);
                                    if running { return false; }
                                    let cap = wlfw_client.cap;
                                    paired.set((cap.chip_id, cap.board_id, cap.fw_version) == (0x120, 0xff, 0x342f0064));
                                    *launch = wlfw_client.mission_address();
                                    if launch.is_none() { return false; }
                                }
                            }
                            Ok(_) => {}
                            Err(e) => { mind::println!("{} W6: WLFW ERROR {:?}", TAG, e); return false; }
                        }
                    }
                    if overflow {
                        mind::println!("{} W5: QRTR RESPONSE QUEUE FULL OR OVERSIZED", TAG);
                        return false;
                    }
                }
            }
            _ => if !running { mind::time::sleep(1); }
        }

        true
    };
    loop {
        let mut launch = None;
        if !modem(false, &mut launch) {
            if TRACE_SERVICES {
                mind::println!("{} W5: PANEL SERVICE TX {}", TAG, trace);
            }
            return;
        }
        if BEFORE_WLFW { continue; }
        if launch.is_some() {
            if ce_device.is_some() { return; }
            ce_device = CeDevice::open().map(core::mem::ManuallyDrop::new);
            if let (Some(dev), Some(mac)) = (ce_device.as_deref_mut(), launch) {
                if let Err(e) = scratch.startup.start(&mut dev.io, &mut dev.memory, mac, mind::time::uptime_ms()) {
                    mind::println!("{} W7: CE START REFUSED {:?}", TAG, e);
                }
            } else {
                mind::println!("{} W7: NO CE OR PRIVATE DMA GRANT", TAG);
            }
        }
        if scratch.startup.state == startup::State::Running {
            if let Some(dev) = ce_device.as_deref_mut() {
                match scratch.startup.poll(&mut dev.io, &mut dev.memory, mind::time::uptime_ms()) {
                    startup::State::Ready => {
                        mind::println!("{} W7: WMI READY, DMS MATCH, NO ASSOCIATION", TAG);
                        let station = scratch.startup.radio.station_services;
                        mind::println!("{} W7: MGMT TX WMI {} HTT {} PEER CONF {} REGDB {}", TAG,
                            station.management_wmi, station.management_htt, station.peer_confirmation, station.regulatory_db);
                        mind::println!("{} W7: COEX SAR SERVICE 50 {} (CAPABILITY ONLY)", TAG, station.coex_sar);
                        if survey {
                            if let Err(e) = scratch.startup.survey(&mut dev.io, &mut dev.memory, mind::time::uptime_ms()) {
                                mind::println!("{} W7: SURVEY REFUSED {:?}, RESET REQUIRED", TAG, e);
                            }
                        }
                    }
                    startup::State::SurveyDone => {
                        completed += 1;
                        mind::println!("{} W7: PASSIVE SURVEY COMPLETE, {} BSS, NO ASSOCIATION (ROUND {})",
                            TAG, scratch.startup.radio.heard().len(), completed);
                        let candidates = scratch.startup.radio.heard().iter().filter(|b| wcn_wifi::station::supported(b)).count();
                        mind::println!("{} W7: {} WPA2 CCMP CANDIDATES, PASSIVE ONLY", TAG, candidates);
                        if compare {
                            if !paired.get() || !private || scratch.startup.radio.pop_event() != Some(wmi_htt::RadioEvent::ScanDone) { return; }
                            let Ok((radio, device)) = scratch.startup.station_parts(&mut dev.io, &mut dev.memory, mind::time::uptime_ms) else {
                                mind::println!("{} W8: B54 TRANSPORT REFUSED", TAG);
                                return;
                            };
                            if !startup::confirmed_trial(comparison_status, mind::time::uptime_ms, |ms| { mind::time::sleep(ms); })
                                || !modem(true, &mut None) || !matches!(comparison_status(2000), Some(true)) {
                                mind::println!("{} W8: B54 NO CONFIRMED TRANSPORT, NO COMPARISON", TAG);
                                return;
                            }
                            mind::println!("{} W8: B54 TRIAL CONFIRMED AFTER SURVEY", TAG);
                            let mut stopped = false;
                            let result = device.compare_uz(radio, |ms| { mind::time::sleep(ms); }, |cap, sent, done, check| {
                                stopped = check.stopped;
                                mind::println!("{} W8: COMPARISON COMPLETION {:?}", TAG, check.completion);
                                mind::println!("{} W8: UZ B54 CAP {} START {:?} VDEV {:?} STAT {:?}/{} SENT {} DONE {} STOP {}", TAG,
                                    cap, check.start_max_dbm, check.vdev_limit_raw, check.stats, check.stats_len, sent, done, stopped);
                            });
                            mind::println!("{} W8: UZ B54 RESULT {:?}", TAG, result);
                            if startup::keep_modem(mode, private, stopped) {
                                while modem(true, &mut None) { mind::time::sleep(2); }
                            }
                            return;
                        }
                        if !station_build && mode == startup::Mode::PowerCheck {
                            if scratch.startup.radio.pop_event() != Some(wmi_htt::RadioEvent::ScanDone) {
                                mind::println!("{} W8: NO SURVEY EVENT", TAG);
                                return;
                            }
                            // Passive radio query without an endpoint, peer, key material or data path.
                            let stopped = match scratch.startup.station_parts(&mut dev.io, &mut dev.memory, mind::time::uptime_ms) {
                                Ok((radio, mut device)) if radio.can_rescan() => {
                                    let probe = option_env!("MIND_POCO_RATE_PROBE");
                                    let requested = if matches!(probe, Some("ofdm6-low" | "vdev2")) { 2 } else { 10 };
                                    let vdev = matches!(probe, Some("vdev2" | "vdev5"));
                                    let vdev_step = probe == Some("vdev-step");
                                    let step = probe == Some("pdev-step");
                                    let rate = matches!(probe, Some("ofdm6" | "ofdm6-low"));
                                    let result = device.set_country(radio, *b"UZ", &[(8, requested, false)])
                                        .and_then(|_| {
                                            let wait = |ms| { mind::time::sleep(ms); };
                                            if vdev_step {
                                                device.check_vdev_step(radio, wait)
                                            } else if step {
                                                device.check_pdev_step(radio, wait)
                                            } else if vdev {
                                                device.check_vdev(radio, wait)
                                            } else if rate {
                                                device.check_rate(radio, wait)
                                            } else { device.check_power(radio, 8, wait) }
                                        });
                                    let state = device.check();
                                    mind::println!("{} W8: {} {:?} {:?}", TAG, device.stage(), result, state);
                                    mind::println!("{} W8: POWER {:?} TX {:?} RX {:?} MASK {:?} MAX {:?} STATS {:?}/{} STOP {} WAIT_MS {:?}", TAG,
                                        state.tpc, state.start_tx_streams, state.start_rx_streams, state.start_mask,
                                        state.start_max_dbm, state.stats, state.stats_len, state.stopped, state.settling_ms);
                                    mind::println!("{} W8: START MAC/PDEV {:?} TPC PDEV {:?}", TAG, state.start_pdev, state.pdev);
                                    if rate || vdev || step || vdev_step {
                                        mind::println!("{} W8: PASSIVE LIST8 SUBMITTED {} CAP {}", TAG, state.list_submitted, state.cap_dbm);
                                    }
                                    if vdev_step {
                                        mind::println!("{} W8: VDEV STEP LAST RAW {:?} BEFORE {:?}/{} RAW4 {:?}/{} RAW2 {:?}/{} STOP {}", TAG,
                                            state.vdev_limit_raw, state.stats, state.stats_len, state.lower_stats,
                                            state.lower_stats_len, state.final_stats, state.final_stats_len, state.stopped);
                                    }
                                    if step {
                                        mind::println!("{} W8: PDEV STEP 5 TO 2 BEFORE {:?}/{} AFTER {:?}/{} STOP {}", TAG,
                                            state.stats, state.stats_len, state.lower_stats, state.lower_stats_len, state.stopped);
                                    }
                                    if vdev {
                                        mind::println!("{} W8: VDEV0 RAW LIMIT SUBMITTED {:?} GET {:?} STOP {}", TAG,
                                            state.vdev_limit_raw, state.vdev_power, state.stopped);
                                    }
                                    if rate {
                                        mind::println!("{} W8: OFDM6 PDEV1 {:?} STOP {}", TAG, state.ofdm6, state.stopped);
                                        mind::println!("{} W8: PDEV1 TPC {:?} STOP {}", TAG, state.first_table, state.stopped);
                                    }
                                    state.stopped
                                }
                                Ok(_) => { mind::println!("{} W8: RADIO NOT IDLE", TAG); return; }
                                Err(e) => { mind::println!("{} W8: TRANSPORT REFUSED {:?}", TAG, e); return; }
                            };
                            if startup::keep_modem(mode, private, stopped) {
                                // Leave CE and WMI untouched even if the power reply was refused.
                                mind::println!("{} W8: MODEM SERVICE ONLY AFTER STOP", TAG);
                                while modem(true, &mut None) { mind::time::sleep(2); }
                                mind::println!("{} W8: MODEM SERVICE ENDED, RESET REQUIRED", TAG);
                            }
                            return;
                        }
                        if mode == startup::Mode::Station {
                            station_service::run(&mut scratch.startup, dev, &mut scratch.station,
                                private && paired.get(), || modem(true, &mut None));
                            return;
                        }
                        if mode == startup::Mode::Peer {
                            let ap = scratch.startup.radio.heard().iter().filter(|b| wcn_wifi::station::supported(b))
                                .min_by_key(|b| b.signal).map(|b| b.bssid);
                            if scratch.startup.radio.pop_event() != Some(wmi_htt::RadioEvent::ScanDone) {
                                mind::println!("{} W7: MISSING SCAN EVENT, RESET REQUIRED", TAG);
                            } else if let Some(ap) = ap {
                                if let Err(e) = scratch.startup.check_peer(&mut dev.io, &mut dev.memory, ap, mind::time::uptime_ms()) {
                                    mind::println!("{} W7: LOCAL PEER CHECK REFUSED {:?}", TAG, e);
                                }
                            } else {
                                mind::println!("{} W7: NO PEER CANDIDATE", TAG);
                            }
                        } else if mode == startup::Mode::Receive {
                            mind::println!("{} W7: HTT FULL REORDER {}", TAG, scratch.startup.radio.full_reorder);
                            if scratch.startup.radio.pop_event() != Some(wmi_htt::RadioEvent::ScanDone) {
                                mind::println!("{} W7: MISSING SCAN EVENT, RESET REQUIRED", TAG);
                            } else if let Err(e) = scratch.startup.check_receive(&mut dev.io, &mut dev.memory, mind::time::uptime_ms()) {
                                mind::println!("{} W7: HTT CHECK REFUSED {:?}", TAG, e);
                            } else if let startup::State::RxDone(_) = scratch.startup.state {
                                mind::println!("{} W7: HTT QUEUE EMPTY, NO PACKETS VERIFIED", TAG);
                            }
                        } else if let startup::Mode::Channel(channel) = mode {
                            if scratch.startup.radio.pop_event() != Some(wmi_htt::RadioEvent::ScanDone) {
                                mind::println!("{} W7: MISSING SCAN EVENT, RESET REQUIRED", TAG);
                            } else if let Err(e) = scratch.startup.check_channel(&mut dev.io, &mut dev.memory, channel, mind::time::uptime_ms()) {
                                mind::println!("{} W7: CHANNEL CHECK REFUSED {:?}", TAG, e);
                            }
                        } else if mode == startup::Mode::Repeat && completed < startup::SURVEYS {
                            if scratch.startup.radio.pop_event() != Some(wmi_htt::RadioEvent::ScanDone) {
                                mind::println!("{} W7: MISSING SCAN EVENT, RESET REQUIRED", TAG);
                            } else if let Err(e) = scratch.startup.rescan(&mut dev.io, &mut dev.memory, mind::time::uptime_ms()) {
                                mind::println!("{} W7: RESCAN REFUSED {:?}, RESET REQUIRED", TAG, e);
                            }
                        }
                    }
                    startup::State::RxDone(r) =>
                        mind::println!("{} W7: HTT INDICATIONS {} COMPLETED {} DIX CANDIDATES {}, NO DELIVERY",
                            TAG, r.indications, r.completed, r.ethernet),
                    startup::State::PeerReleased(count) =>
                        mind::println!("{} W7: LOCAL HTT PEER MAP AND UNMAP CONFIRMED FOR {} IDS, NO ASSOCIATION", TAG, count),
                    startup::State::ChannelStopped =>
                        mind::println!("{} W7: STATION CHANNEL START AND STOP CONFIRMED, NO ASSOCIATION", TAG),
                    startup::State::Failed(e) => {
                        if mode == startup::Mode::Peer {
                            use ce::CeBus;
                            for pipe in [1, 2, 3] {
                                let base = ce::ce_base(pipe);
                                mind::println!("{} W7: CE{} SR {}/{} DR {}/{}", TAG, pipe,
                                    CeBus::read32(&dev.io, base + ce::REG_CURRENT_SRRI), CeBus::read32(&dev.io, base + ce::REG_SR_WR_INDEX),
                                    CeBus::read32(&dev.io, base + ce::REG_CURRENT_DRRI), CeBus::read32(&dev.io, base + ce::REG_DR_WR_INDEX));
                            }
                            mind::println!("{} W7: PEER {}", TAG, scratch.startup.peer_progress());
                        }
                        mind::println!("{} W7: CE STOPPED {:?}, RESET REQUIRED", TAG, e);
                    }
                    _ => {}
                }
            }
        }
    }
}
