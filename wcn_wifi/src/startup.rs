//! Bounded JR510 HTC/WMI bring-up on one private, uncached DMA grant (100005-MOB-0045).
use crate::ce::*;
use crate::htc::{self, Event, Htc};
use crate::jr510::{WLAN_MSA_BASE, WLAN_MSA_SIZE};
use crate::wmi_htt::{self as wmi, WcnRadio, WmiIter};

#[cfg(not(test))]
#[path = "startup/device.rs"]
pub mod device;
#[path = "htt_receive.rs"]
mod htt_receive;
const HTT_BATCH_LIMIT: usize = 16;

pub use wmi::{Pool, POOL_SIZE, SURVEY_POOL_SIZE};
use wmi::BUF;
const RX_LIMIT: usize = 12;
pub const SURVEYS: usize = 3;
const CTRL: usize = 0x18;
const SR_WATERMARK: usize = 0x4c;
const DR_WATERMARK: usize = 0x50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Ready,
    Station,
    PowerCheck,
    Compare,
    Survey,
    Repeat,
    Peer,
    Channel(u8),
    Receive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelStop { None, Power, Link, Hello, Announce, Locator, AfterLocator, StoragePause, StorageOpen, AfterOpen, BeforeIo, Io(u8), BeforeTftp, Discovery, Invalid }

// Reject misspelled panel trials before they can fall through to an ordinary radio probe.
pub const fn panel_stop(probe: Option<&str>) -> PanelStop {
    let Some(name) = probe else { return PanelStop::None };
    match name.as_bytes() {
        b"panel-rpm-only" => PanelStop::Power,
        b"panel-before-qrtr" => PanelStop::Link,
        b"panel-qrtr-hello" => PanelStop::Hello,
        b"panel-first-request" => PanelStop::Announce,
        b"panel-one-locator" => PanelStop::Locator,
        b"panel-after-locator" => PanelStop::AfterLocator,
        b"panel-storage-pause" => PanelStop::StoragePause,
        b"panel-storage-open" => PanelStop::StorageOpen,
        b"panel-after-open" => PanelStop::AfterOpen,
        b"panel-before-io" => PanelStop::BeforeIo,
        b"panel-one-io" => PanelStop::Io(1),
        b"panel-two-io" => PanelStop::Io(2),
        b"panel-three-io" => PanelStop::Io(3),
        b"panel-four-io" => PanelStop::Io(4),
        b"panel-five-io" => PanelStop::Io(5),
        b"panel-before-tftp" => PanelStop::BeforeTftp,
        b"panel-before-wlfw" => PanelStop::Discovery,
        [b'p', b'a', b'n', b'e', b'l', ..] => PanelStop::Invalid,
        _ => PanelStop::None,
    }
}

// Extend the no-dispatch observation past the former WLFW discovery time.
pub fn storage_pause_ms(stop: PanelStop) -> Option<usize> {
    matches!(stop, PanelStop::StoragePause).then_some(4_000)
}

pub fn panel_allowed(mode: Mode, slot_b: bool, trial: u32, bench: Option<&str>, usb: Option<&str>, mixed: bool) -> bool {
    mode == Mode::PowerCheck && slot_b && trial == 1 && bench == Some("sd-power8") && usb == Some("1") && !mixed
}

// A diagnostic peer may speak first. Keep both directions separate until the FIFO drains.
#[derive(Default)]
pub struct PanelHello {
    sent: bool,
    received: bool,
}

impl PanelHello {
    pub fn sent(&mut self) { self.sent = true; }

    pub fn receive(&mut self, wire: &[u8]) -> bool {
        use crate::qcom_ipc::qrtr::*;
        let Ok((h, body)) = decode_packet(wire) else { return false; };
        if h.src_node != 0 || !matches!(h.dst_node, LOCAL_NODE_AP | NODE_BCAST)
            || h.src_port != PORT_CTRL || h.dst_port != PORT_CTRL || h.pkt_type != PKT_HELLO
            || wire.len() != HEADER_SIZE + CTRL_SIZE || body.len() != CTRL_SIZE
            || !matches!(decode_ctrl(h.pkt_type, body), Ok(CtrlMsg::Hello)) {
            return false;
        }
        self.received = true;
        true
    }

    pub fn complete(&self, busy: bool) -> bool { self.sent && self.received && !busy }
}

// Leave time to observe the first shell frame before the enrolled diagnostic.
pub fn panel_observation_ms(mode: Mode, private: bool) -> Option<usize> {
    (private && matches!(mode, Mode::PowerCheck | Mode::Compare)).then_some(6_000)
}

// Only service the modem transport once the private diagnostic has an acknowledged vdev stop.
pub fn keep_modem(mode: Mode, private: bool, stopped: bool) -> bool {
    matches!(mode, Mode::PowerCheck | Mode::Compare) && private && stopped
}

// A stale cable offer after disk confirmation cannot replace the running release.
pub fn comparison_record(trial: bool, slot: u8, recorded: u8, version: u64, confirmed: bool, staged: u64, failure: &str) -> Option<bool> {
    (trial && slot == b'B' && recorded == slot && version == 54 && staged == 0
        && (failure.is_empty() || confirmed && failure == "check: Older")).then_some(confirmed)
}

// Wait only for the same trial's disk record, never for a replacement image or another boot.
pub fn confirmed_trial(mut status: impl FnMut(u32) -> Option<bool>, now: fn() -> usize, sleep: fn(usize)) -> bool {
    let start = now();
    let left = || 50_000usize.saturating_sub(now().wrapping_sub(start));
    for _ in 0..100 {
        let remaining = left();
        if remaining == 0 { return false; }
        let state = status(remaining as u32);
        if left() == 0 { return false; }
        match state {
            Some(true) => return true,
            Some(false) => sleep(500.min(left())),
            None => return false,
        }
    }
    false
}

pub fn mode(args: &str) -> Option<Mode> {
    let mut selected = Mode::Ready;
    for arg in args.split_whitespace().filter(|a| a.starts_with("passive24") || a.starts_with("station") || a.starts_with("compare")) {
        if selected != Mode::Ready { return None; }
        selected = match arg {
            "compare8-b54" => Mode::Compare,
            "station24" => Mode::Station,
            "passive24" => Mode::Survey,
            "passive24-repeat" => Mode::Repeat,
            "passive24-peer" => Mode::Peer,
            "passive24-uz-power8" => Mode::PowerCheck,
            "passive24-rx" => Mode::Receive,
            _ => {
                let ch = arg.strip_prefix("passive24-tune=")?.parse::<u8>().ok()?;
                if !wmi::JR510_SURVEY.contains(&ch) { return None; }
                Mode::Channel(ch)
            }
        };
    }
    Some(selected)
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Error {
    Pool,
    Busy,
    Peer,
    Index,
    Descriptor,
    Timeout,
    Protocol,
    Limit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Running,
    Ready,
    SurveyDone,
    PeerReleased(usize),
    ChannelStopped,
    RxDone(htt_receive::Report),
    Failed(Error),
}

#[derive(Clone, Copy, Debug)]
enum Pipe {
    Control,
    Receive,
    HttRx,
    HttTx,
    Init,
}

impl Pipe {
    fn layout(self) -> (usize, usize, usize, usize, usize) {
        // Pipe number, descriptor offset, payload offset, ring size, exchange limit.
        match self {
            Self::Control => (0, 4096, 32768, 16, 3),
            Self::Receive => (2, 0, 8192, 64, RX_LIMIT),
            Self::Init => (3, 5120, 40960, 32, 3 + SURVEYS),
            Self::HttRx => (1, 1024, 49152, 32, 1 + HTT_BATCH_LIMIT),
            Self::HttTx => (4, 2048, 51200, 32, 2),
        }
    }

    fn offset(self, data: usize, index: usize) -> usize {
        let buffers = match self {
            Self::HttRx => 1,
            Self::Init => 4,
            _ => RX_LIMIT,
        };
        data + (index % buffers) * BUF
    }

    fn registers(self) -> (usize, usize) {
        if matches!(self, Self::Receive | Self::HttRx) {
            (REG_DR_WR_INDEX, REG_CURRENT_DRRI)
        } else {
            (REG_SR_WR_INDEX, REG_CURRENT_SRRI)
        }
    }

    fn check(self, io: &impl CeBus) -> Result<(), Error> {
        let base = ce_base(self.layout().0);
        let reg = |r| io.read32(base + r);
        let rx = matches!(self, Self::Receive | Self::HttRx);
        let (peer, host, count) = if rx {
            (
                REG_SR_BA_LO,
                REG_DR_BA_LO,
                if matches!(self, Self::HttRx) { 32 } else { 64 },
            )
        } else {
            (
                REG_DR_BA_LO,
                REG_SR_BA_LO,
                if matches!(self, Self::HttTx) { 256 } else { 32 },
            )
        };
        let addr = reg(peer) as usize;
        let queued = reg(if rx { REG_SR_WR_INDEX } else { REG_DR_WR_INDEX });
        if addr & 7 != 0
            || reg(peer + 4) & 15 != 0
            || reg(peer + 8) != count
            || !(WLAN_MSA_BASE..=WLAN_MSA_BASE + WLAN_MSA_SIZE - count as usize * 16)
                .contains(&addr)
            || queued >= count
            || match self {
                Self::HttRx => queued != 0,
                Self::HttTx | Self::Init => queued == 0,
                _ => queued != 1,
            }
        {
            return Err(Error::Peer);
        }
        if reg(host)
            | reg(host + 4)
            | reg(host + 8)
            | reg(self.registers().0)
            | reg(REG_CURRENT_SRRI)
            | reg(REG_CURRENT_DRRI)
            != 0
        {
            return Err(Error::Busy);
        }
        Ok(())
    }

    fn configure(self, io: &mut impl CeBus, dma: &impl Pool) {
        let (pipe, ring, _, slots, _) = self.layout();
        let ce = ce_base(pipe);
        let addr = (dma.base() + ring as u64) as u32;
        let ctrl = io.read32(ce + CTRL);
        if matches!(self, Self::Receive | Self::HttRx) {
            io.write32(ce + REG_DR_BA_LO, addr);
            io.write32(ce + REG_DR_SIZE, slots as u32);
            io.write32(ce + CTRL, ctrl & !(1 << 18));
            io.write32(ce + DR_WATERMARK, slots as u32);
        } else {
            io.write32(ce + REG_SR_BA_LO, addr);
            io.write32(ce + REG_SR_SIZE, slots as u32);
            let limit = if matches!(self, Self::HttTx) {
                256
            } else {
                BUF as u32
            };
            io.write32(ce + CTRL, (ctrl & !((1 << 17) | 0xffff)) | limit);
            io.write32(ce + SR_WATERMARK, slots as u32);
        }
        dma.barrier();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tune {
    Off,
    Start(u8),
    Starting,
    Stop,
    Stopping,
    Create([u8; 6]),
    Mapping([u8; 6], Option<u16>),
    Delete([u8; 6], PeerIds),
    Unmapping(PeerIds),
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PeerIds {
    ids: [Option<u16>; 2],
    count: usize,
}

impl PeerIds {
    fn next(self) -> usize {
        1 + 2 * self.count - self.ids.iter().flatten().count()
    }
}

struct Survey {
    tune: Tune,
    start: usize,
    round: usize,
    rx_limit: usize,
    sent: usize,
    started: bool,
    tuned: u8,
}

struct Pending {
    pipe: Pipe,
    index: usize,
    start: usize,
}

pub struct Startup {
    pub state: State,
    pub radio: WcnRadio,
    htc: Htc,
    #[cfg(not(test))]
    queue: device::Queue,
    receiver: htt_receive::Receiver,
    pending: Option<Pending>,
    survey: Option<Survey>,
    rx: usize,
    init_sent: bool,
    pool_base: u64,
    frame: [u8; BUF],
    cmd: [u8; 256],
}

impl Startup {
    pub const fn new() -> Self {
        Self {
            state: State::Idle,
            radio: WcnRadio::new(),
            htc: Htc::new(),
            #[cfg(not(test))]
            queue: device::Queue::new(),
            receiver: htt_receive::Receiver::new(),
            pending: None,
            survey: None,
            rx: 0,
            init_sent: false,
            pool_base: 0,
            frame: [0; BUF],
            cmd: [0; 256],
        }
    }

    pub fn start(
        &mut self,
        io: &mut impl CeBus,
        dma: &mut impl Pool,
        mac: [u8; 6],
        now: usize,
    ) -> Result<(), Error> {
        if self.state != State::Idle {
            return Err(Error::Busy);
        }
        let pa = dma.base();
        if !matches!(dma.len(), POOL_SIZE | SURVEY_POOL_SIZE)
            || pa == 0
            || pa & 4095 != 0
            || pa > (1u64 << 32) - dma.len() as u64
            || (pa < (WLAN_MSA_BASE + WLAN_MSA_SIZE) as u64
                && pa + dma.len() as u64 > WLAN_MSA_BASE as u64)
        {
            return Err(Error::Pool);
        }
        Pipe::Receive.check(io)?;
        Pipe::Control.check(io)?;
        self.radio
            .expect_station_address(mac)
            .map_err(|_| Error::Protocol)?;
        for at in (0..dma.len()).step_by(4) {
            dma.store(at, 0);
        }
        dma.barrier();
        self.pool_base = pa;
        if dma.len() == SURVEY_POOL_SIZE {
            self.radio.bind_station_pool(dma).map_err(|_| Error::Pool)?;
        }
        Pipe::Receive.configure(io, dma);
        Pipe::Control.configure(io, dma);
        self.state = State::Running;
        let result = self.post(io, dma, Pipe::Receive, 0, 0, now);
        if let Err(e) = result {
            self.fail(e);
        }
        result
    }

    fn post(
        &mut self,
        io: &mut impl CeBus,
        dma: &mut impl Pool,
        pipe: Pipe,
        i: usize,
        n: usize,
        now: usize,
    ) -> Result<(), Error> {
        let (number, ring, data, slots, mut limit) = pipe.layout();
        if let (Pipe::Receive, Some(run)) = (pipe, self.survey.as_ref()) {
            limit = run.rx_limit;
        }
        let (wr, rd) = pipe.registers();
        let ce = ce_base(number);
        if i >= limit || n > BUF || (n == 0) != matches!(pipe, Pipe::Receive | Pipe::HttRx) {
            return Err(Error::Limit);
        }
        let slot = i % slots;
        if io.read32(ce + wr) != slot as u32 || io.read32(ce + rd) != slot as u32 {
            return Err(Error::Index);
        }
        // One in flight. A buffer is reusable only after its previous descriptor completed.
        let buf = pipe.offset(data, i);
        for (j, bytes) in self.frame[..n].chunks(4).enumerate() {
            let mut word = [0; 4];
            word[..bytes.len()].copy_from_slice(bytes);
            dma.store(buf + 4 * j, u32::from_le_bytes(word));
        }
        let desc = ring + 16 * slot;
        dma.store(desc, (dma.base() + buf as u64) as u32);
        dma.store(desc + 4, 0);
        dma.store(desc + 8, n as u32);
        dma.store(desc + 12, 0);
        dma.barrier();
        io.write32(ce + wr, ((slot + 1) % slots) as u32);
        if matches!(pipe, Pipe::HttRx) && i == 0 {
            return Ok(());
        }
        self.pending = Some(Pending {
            pipe,
            index: i,
            start: now,
        });
        Ok(())
    }

    /// Opt-in JR510 bench step. Any failure after READY needs a fresh modem and DMA grant.
    pub fn survey(
        &mut self,
        io: &mut impl CeBus,
        dma: &mut impl Pool,
        now: usize,
    ) -> Result<(), Error> {
        if self.state != State::Ready
            || !self.radio.ready
            || self.radio.scanning
            || self.survey.is_some()
        {
            return Err(Error::Busy);
        }
        self.state = State::Running;
        self.survey = Some(Survey {
            tune: Tune::Off,
            start: now,
            round: 0,
            rx_limit: 256,
            sent: 0,
            started: false,
            tuned: 0,
        });
        let result = self.start_htt(io, dma, now);
        if let Err(e) = result {
            self.fail(e);
        }
        result
    }

    /// Reuse a completed session only after the consumer takes its scan-done event.
    pub fn rescan(
        &mut self,
        io: &mut impl CeBus,
        dma: &mut impl Pool,
        now: usize,
    ) -> Result<(), Error> {
        if self.state != State::SurveyDone || self.pending.is_some() || !self.radio.can_rescan() {
            return Err(Error::Busy);
        }
        let run = self.survey.as_mut().ok_or(Error::Busy)?;
        if run.round + 1 >= SURVEYS { return Err(Error::Limit); }
        if dma.len() != SURVEY_POOL_SIZE || dma.base() != self.pool_base { return Err(Error::Pool); }
        run.start = now;
        run.round += 1;
        run.rx_limit = self.rx + 256;
        run.sent = 2;
        run.tuned = 0;
        run.started = false;
        self.state = State::Running;
        let result = self.survey_next(io, dma, now);
        if let Err(e) = result { self.fail(e); }
        result
    }

    /// One channel check after the first passive survey, before any association or rescan.
    pub fn check_channel(
        &mut self,
        io: &mut impl CeBus,
        dma: &mut impl Pool,
        channel: u8,
        now: usize,
    ) -> Result<(), Error> {
        if self.state != State::SurveyDone || self.pending.is_some() || !self.radio.can_rescan() {
            return Err(Error::Busy);
        }
        let run = self.survey.as_mut().ok_or(Error::Busy)?;
        if run.round != 0 || run.tune != Tune::Off { return Err(Error::Busy); }
        if dma.len() != SURVEY_POOL_SIZE || dma.base() != self.pool_base { return Err(Error::Pool); }
        if !wmi::JR510_SURVEY.contains(&channel) || !self.radio.heard().iter().any(|b| b.channel == channel) {
            return Err(Error::Peer);
        }
        run.start = now;
        run.rx_limit = self.rx + 64;
        run.tune = Tune::Start(channel);
        self.state = State::Running;
        let result = self.survey_next(io, dma, now);
        if let Err(e) = result { self.fail(e); }
        result
    }

    /// One firmware-local peer on the idle station, with no channel start or over-the-air exchange.
    pub fn check_peer(&mut self, io: &mut impl CeBus, dma: &mut impl Pool, bssid: u64, now: usize) -> Result<(), Error> {
        if self.state != State::SurveyDone || self.pending.is_some() || !self.radio.can_rescan() {
            return Err(Error::Busy);
        }
        let run = self.survey.as_mut().ok_or(Error::Busy)?;
        if run.round != 0 || run.tune != Tune::Off || run.sent != 3 { return Err(Error::Busy); }
        if dma.len() != SURVEY_POOL_SIZE || dma.base() != self.pool_base { return Err(Error::Pool); }
        if self.radio.htt_version != (3, 109) || bssid == 0 || bssid == self.radio.mac || bssid >> 48 != 0
            || bssid & (1 << 40) != 0 || !self.radio.heard().iter().any(|b| b.bssid == bssid)
        {
            return Err(Error::Peer);
        }
        Self::empty_inbox(io, 1)?;
        let mut ap = [0; 6];
        ap.copy_from_slice(&bssid.to_be_bytes()[2..]);
        run.start = now;
        run.rx_limit = self.rx + 16;
        run.tune = Tune::Create(ap);
        self.state = State::Running;
        let result = self.survey_next(io, dma, now);
        if let Err(e) = result { self.fail(e); }
        result
    }

    fn empty_inbox(io: &mut impl CeBus, next: u32) -> Result<(), Error> {
        for reg in [REG_CURRENT_SRRI, REG_SR_WR_INDEX, REG_DR_WR_INDEX, REG_CURRENT_DRRI] {
            if io.read32(ce_base(1) + reg) != next { return Err(Error::Index); }
        }
        Ok(())
    }

    /// Drain a bounded snapshot of CE1, leaving the HTT ring untouched until reset.
    pub fn check_receive(
        &mut self,
        io: &mut impl CeBus,
        dma: &mut impl Pool,
        now: usize,
    ) -> Result<(), Error> {
        if self.state != State::SurveyDone || self.pending.is_some() || !self.radio.can_rescan() {
            return Err(Error::Busy);
        }
        let run = self.survey.as_mut().ok_or(Error::Busy)?;
        if run.round != 0 || run.tune != Tune::Off { return Err(Error::Busy); }
        if !self.radio.full_reorder || self.radio.htt_version != (3, 109) { return Err(Error::Peer); }
        if dma.len() != SURVEY_POOL_SIZE || dma.base() != self.pool_base { return Err(Error::Pool); }
        run.start = now;
        self.state = State::Running;
        let result = self.receive_next(io, dma, now);
        if let Err(e) = result { self.fail(e); }
        result
    }

    fn receive_next(
        &mut self,
        io: &mut impl CeBus,
        dma: &mut impl Pool,
        now: usize,
    ) -> Result<(), Error> {
        let ce = ce_base(1);
        let index = 1 + self.receiver.report.indications;
        let producer = io.read32(ce + REG_SR_WR_INDEX);
        if producer >= 32 || io.read32(ce + REG_CURRENT_SRRI) != index as u32
            || io.read32(ce + REG_DR_WR_INDEX) != index as u32
            || io.read32(ce + REG_CURRENT_DRRI) != index as u32
        {
            return Err(Error::Index);
        }
        if producer == index as u32 || index > HTT_BATCH_LIMIT {
            self.pending = None;
            self.state = State::RxDone(self.receiver.report);
            return Ok(());
        }
        self.post(io, dma, Pipe::HttRx, index, 0, now)
    }

    pub fn peer_progress(&self) -> &'static str {
        match self.survey.as_ref().map(|s| s.tune) {
            Some(Tune::Create(_)) => "BEFORE CREATE",
            Some(Tune::Mapping(_, None)) => "AWAIT MAP",
            Some(Tune::Mapping(_, Some(_))) => "AWAIT SECOND MAP",
            Some(Tune::Delete(_, _)) => "BEFORE DELETE",
            Some(Tune::Unmapping(_)) => "AWAIT UNMAP",
            _ => "SURVEY",
        }
    }

    fn fail(&mut self, error: Error) {
        self.radio.transport_failed();
        self.state = State::Failed(error);
    }

    fn start_htt(
        &mut self,
        io: &mut impl CeBus,
        dma: &mut impl Pool,
        now: usize,
    ) -> Result<(), Error> {
        if dma.len() != SURVEY_POOL_SIZE {
            return Err(Error::Pool);
        }
        Pipe::HttRx.check(io)?;
        Pipe::HttTx.check(io)?;
        let n = wmi::encode_htt_ver_req(&mut self.cmd).map_err(|_| Error::Protocol)?;
        let n = self
            .htc
            .wrap_tx(2, &self.cmd[..n], &mut self.frame)
            .map_err(|_| Error::Protocol)?;
        Pipe::HttRx.configure(io, dma);
        Pipe::HttTx.configure(io, dma);
        self.post(io, dma, Pipe::HttRx, 0, 0, now)?;
        self.post(io, dma, Pipe::HttTx, 0, n, now)
    }

    fn htt_reply(
        &mut self,
        io: &mut impl CeBus,
        dma: &mut impl Pool,
        n: usize,
        now: usize,
    ) -> Result<(), Error> {
        if n != 12 || self.frame[0] != 2 || self.frame[1] & 2 != 0 || self.frame[2..4] != [4, 0] {
            return Err(Error::Protocol);
        }
        let Event::Data {
            endpoint_id: 2,
            payload,
        } = self
            .htc
            .on_rx(&self.frame[..n])
            .map_err(|_| Error::Protocol)?
        else {
            return Err(Error::Protocol);
        };
        if !matches!(
            wmi::decode_htt_rx(payload),
            Ok(wmi::HttEvent::VersionConf {
                major: 3,
                minor: 109
            })
        ) {
            return Err(Error::Protocol);
        }
        self.radio.htt_version = (3, 109);
        let base = dma.base() + POOL_SIZE as u64;
        let n = wmi::encode_htt_rx_ring(base, &mut self.cmd).map_err(|_| Error::Pool)?;
        let n = self
            .htc
            .wrap_tx(2, &self.cmd[..n], &mut self.frame)
            .map_err(|_| Error::Protocol)?;
        self.frame[5] = 1;
        for i in 0..127 {
            dma.store(
                POOL_SIZE + 1024 + 8 * i,
                (base + 4096 + (i * BUF) as u64) as u32,
            );
        }
        dma.barrier();
        dma.store(POOL_SIZE, 127);
        dma.barrier();
        self.post(io, dma, Pipe::HttTx, 1, n, now)
    }

    fn survey_next(
        &mut self,
        io: &mut impl CeBus,
        dma: &mut impl Pool,
        now: usize,
    ) -> Result<(), Error> {
        let run = self.survey.as_mut().ok_or(Error::Protocol)?;
        if self.htc.credits(1) == 1 {
            let len = match (run.tune, run.sent) {
                (Tune::Off, 0) => wmi::passive_channels(wmi::JR510_SURVEY, &mut self.cmd),
                (Tune::Off, 1) => {
                    let mac = self.radio.mac.to_be_bytes();
                    wmi::station_vdev(
                        [mac[2], mac[3], mac[4], mac[5], mac[6], mac[7]],
                        &mut self.cmd,
                    )
                }
                (Tune::Off, 2) => self.radio.build_survey(now, &mut self.cmd),
                (Tune::Create(ap), 3) => {
                    Self::empty_inbox(io, 1)?;
                    run.tune = Tune::Mapping(ap, None);
                    wmi::station_peer(ap, true, &mut self.cmd)
                }
                (Tune::Delete(ap, ids), 4) => {
                    Self::empty_inbox(io, ids.next() as u32)?;
                    run.tune = Tune::Unmapping(ids);
                    wmi::station_peer(ap, false, &mut self.cmd)
                }
                (Tune::Start(ch), 3) => {
                    run.tune = Tune::Starting;
                    wmi::passive_start(ch, &mut self.cmd)
                }
                (Tune::Stop, 4) => {
                    run.tune = Tune::Stopping;
                    wmi::station_stop(&mut self.cmd)
                }
                _ => return self.post(io, dma, Pipe::Receive, self.rx, 0, now),
            }
            .map_err(|_| Error::Protocol)?;
            let n = self
                .htc
                .wrap_tx(1, &self.cmd[..len], &mut self.frame)
                .map_err(|_| Error::Protocol)?;
            run.sent += 1;
            let index = run.sent + run.round;
            self.frame[5] = index as u8;
            return self.post(io, dma, Pipe::Init, index, n, now);
        }
        self.post(io, dma, Pipe::Receive, self.rx, 0, now)
    }

    fn survey_rx(&mut self, n: usize) -> Result<(), Error> {
        let run = self.survey.as_mut().ok_or(Error::Protocol)?;
        let pkt = &self.frame[..n];
        let h = htc::FrameHeader::decode(pkt).map_err(|_| Error::Protocol)?;
        if h.payload_len as usize + htc::HEADER_SIZE != n || h.endpoint_id > 1 {
            return Err(Error::Protocol);
        }
        let before = self.htc.credits(1);
        let event = self.htc.on_rx(pkt).map_err(|_| Error::Protocol)?;
        if self.htc.credits(1) > 1 {
            return Err(Error::Protocol);
        }
        match event {
            Event::TrailerOnly if self.htc.credits(1) == 1 && before == 0 => {}
            Event::Data {
                endpoint_id: 1,
                payload,
            } => {
                let (id, mut iter) = WmiIter::parse(payload).map_err(|_| Error::Protocol)?;
                let (tag, head) = iter
                    .next_tlv()
                    .map_err(|_| Error::Protocol)?
                    .ok_or(Error::Protocol)?;
                if id == wmi::WMI_UPDATE_STATS_EVENTID {
                    // JR510 sends two opaque statistics reports before VDEV_STOPPED.
                    if run.tune != Tune::Stopping || tag != 70 || head.len() != 56 {
                        return Err(Error::Protocol);
                    }
                    for (kind, len) in [(wmi::TAG_ARRAY_BYTE, 164), (544, 4),
                        (wmi::TAG_ARRAY_STRUCT, 0), (wmi::TAG_ARRAY_STRUCT, 0), (wmi::TAG_ARRAY_STRUCT, 0)]
                    {
                        let (field, data) = iter.next_tlv().map_err(|_| Error::Protocol)?
                            .ok_or(Error::Protocol)?;
                        if field != kind || (data.len() != len && !(kind == wmi::TAG_ARRAY_BYTE && data.is_empty())) {
                            return Err(Error::Protocol);
                        }
                    }
                    if iter.next_tlv().map_err(|_| Error::Protocol)?.is_some() {
                        return Err(Error::Protocol);
                    }
                    return Ok(());
                }
                if id == wmi::WMI_WLAN_FREQ_AVOID_EVENTID {
                    // An empty exclusion list changes neither the channel set nor scan progress.
                    if tag == wmi::TAG_STRUCT_AVOID_FREQ_RANGES && head == [0; 4]
                        && iter.next_tlv().map_err(|_| Error::Protocol)? == Some((wmi::TAG_ARRAY_STRUCT, &[][..]))
                        && iter.next_tlv().map_err(|_| Error::Protocol)?.is_none()
                    {
                        return Ok(());
                    }
                    return Err(Error::Protocol);
                }
                if id == wmi::WMI_ROAM_SCAN_CHANNEL_LIST_EVENTID {
                    // An unsolicited empty roam list on disconnect is not the stop acknowledgement.
                    if run.tune == Tune::Stopping && tag == 871 && head.len() == 44
                        && head[..8] == [0; 8] && head[40..] == [0; 4]
                        && iter.next_tlv().map_err(|_| Error::Protocol)? == Some((wmi::TAG_ARRAY_UINT32, &[][..]))
                        && iter.next_tlv().map_err(|_| Error::Protocol)?.is_none()
                    {
                        return Ok(());
                    }
                    return Err(Error::Protocol);
                }
                let mut extra = false;
                while iter.next_tlv().map_err(|_| Error::Protocol)?.is_some() { extra = true; }
                match (id, tag) {
                    // vdev zero, request zero, start (not restart), firmware status OK.
                    (wmi::WMI_VDEV_START_RESP_EVENTID, 40)
                        if run.tune == Tune::Starting && !extra
                            && matches!(head.len(), 16 | 44) && head[..16] == [0; 16] =>
                    {
                        run.tune = Tune::Stop;
                    }
                    (wmi::WMI_VDEV_STOPPED_EVENTID, 41)
                        if run.tune == Tune::Stopping && head == [0; 4] && !extra =>
                    {
                        self.state = State::ChannelStopped;
                        self.pending = None;
                    }
                    (0x401f, 792) if head.len() == 8 => {}
                    (0x4002, 38) if run.sent >= 3 && head.len() >= 24 => {}
                    (wmi::WMI_MGMT_RX_EVENTID, wmi::TAG_STRUCT_MGMT_RX_HDR) if run.tuned != 0 => {
                        self.radio
                            .on_wmi_event(payload)
                            .map_err(|_| Error::Protocol)?;
                    }
                    (wmi::WMI_SCAN_EVENTID, wmi::TAG_STRUCT_SCAN_EVENT)
                        if run.tune == Tune::Off && run.sent == 3 && head.len() >= 24 =>
                    {
                        let word = |i| {
                            u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]])
                        };
                        if word(12) != wmi::SCAN_REQUEST || word(20) != 0 {
                            return Err(Error::Protocol);
                        }
                        let scan = self.radio.scan_id();
                        if word(16) != scan {
                            if (scan - run.round as u32..scan).contains(&word(16)) {
                                return Ok(());
                            }
                            return Err(Error::Protocol);
                        }
                        match word(0) {
                            1 if !run.started => run.started = true,
                            8 if run.started => {
                                let bit = wmi::JR510_SURVEY
                                    .iter()
                                    .position(|&ch| word(8) == 2407 + 5 * u32::from(ch))
                                    .ok_or(Error::Protocol)?;
                                run.tuned |= 1 << bit;
                            }
                            2 if word(4) == 0
                                && run.tuned == (1 << wmi::JR510_SURVEY.len()) - 1 =>
                            {
                                self.radio
                                    .on_wmi_event(payload)
                                    .map_err(|_| Error::Protocol)?;
                                if self.radio.scanning {
                                    return Err(Error::Protocol);
                                }
                                self.state = State::SurveyDone;
                                self.pending = None;
                            }
                            _ => return Err(Error::Protocol),
                        }
                    }
                    _ => return Err(Error::Protocol),
                }
            }
            _ => return Err(Error::Protocol),
        }
        Ok(())
    }

    pub fn poll(&mut self, io: &mut impl CeBus, dma: &mut impl Pool, now: usize) -> State {
        if self.state == State::Running {
            if let Err(e) = self.advance(io, dma, now) {
                self.fail(e);
            }
        }
        self.state
    }

    fn advance(
        &mut self,
        io: &mut impl CeBus,
        dma: &mut impl Pool,
        now: usize,
    ) -> Result<(), Error> {
        if dma.base() != self.pool_base || self.survey.is_some() && dma.len() != SURVEY_POOL_SIZE {
            return Err(Error::Pool);
        }
        let p = self.pending.as_ref().ok_or(Error::Index)?;
        if now.wrapping_sub(p.start) >= 1000
            || self
                .survey
                .as_ref()
                .is_some_and(|s| now.wrapping_sub(s.start) >= 3000)
        {
            return Err(Error::Timeout);
        }
        let (number, ring, data, slots, _) = p.pipe.layout();
        let (wr, rd) = p.pipe.registers();
        let ce = ce_base(number);
        let slot = p.index % slots;
        let next = (slot + 1) % slots;
        if io.read32(ce + wr) != next as u32 {
            return Err(Error::Index);
        }
        let done = io.read32(ce + rd) as usize;
        if done == slot {
            return Ok(());
        }
        if done != next {
            return Err(Error::Index);
        }
        dma.barrier();
        // Upon CE3 completion, expect the peer confirmation on CE1 before reading further WMI credits.
        if matches!(p.pipe, Pipe::Init) {
            match self.survey.as_ref().map(|run| run.tune) {
                Some(Tune::Mapping(_, None)) => return self.post(io, dma, Pipe::HttRx, 1, 0, now),
                Some(Tune::Unmapping(ids)) => return self.post(io, dma, Pipe::HttRx, ids.next(), 0, now),
                _ => {}
            }
        }
        if matches!(p.pipe, Pipe::HttTx) {
            if p.index == 0 {
                self.pending = Some(Pending {
                    pipe: Pipe::HttRx,
                    index: 0,
                    start: now,
                });
                return Ok(());
            }
            return self.survey_next(io, dma, now);
        }
        if matches!(p.pipe, Pipe::Receive | Pipe::HttRx) {
            let buf = p.pipe.offset(data, p.index);
            let desc = ring + slot * 16;
            let n = (dma.load(desc + 8) & 0xffff) as usize;
            if !(8..=BUF).contains(&n)
                || dma.load(desc) as u64 != dma.base() + buf as u64
                || dma.load(desc + 4) & 15 != 0
            {
                return Err(Error::Descriptor);
            }
            for (j, bytes) in self.frame[..n].chunks_mut(4).enumerate() {
                bytes.copy_from_slice(&dma.load(buf + 4 * j).to_le_bytes()[..bytes.len()]);
            }
            if matches!(p.pipe, Pipe::HttRx) {
                if p.index == 0 { return self.htt_reply(io, dma, n, now); }
                let pkt = &self.frame[..n];
                let header = htc::FrameHeader::decode(pkt).map_err(|_| Error::Protocol)?;
                if header.endpoint_id != 2 || header.flags != 0 || header.payload_len as usize + htc::HEADER_SIZE != n {
                    return Err(Error::Protocol);
                }
                let payload = &pkt[htc::HEADER_SIZE..];
                let run = self.survey.as_mut().ok_or(Error::Protocol)?;
                match run.tune {
                    Tune::Mapping(ap, first) => {
                        if p.index != 1 + usize::from(first.is_some()) || payload.len() != 12 || payload[..2] != [3, 0]
                            || payload[4..10] != ap || payload[10..] != [0, 0]
                        {
                            return Err(Error::Protocol);
                        }
                        let id = u16::from_le_bytes([payload[2], payload[3]]);
                        if id >= 1 << 11 { return Err(Error::Peer); }
                        if first == Some(id) { return Err(Error::Peer); }
                        // JR510 can queue two distinct HTT IDs for the same address on vdev zero.
                        if first.is_none() && io.read32(ce_base(1) + REG_SR_WR_INDEX) == 3 {
                            run.tune = Tune::Mapping(ap, Some(id));
                            return self.post(io, dma, Pipe::HttRx, 2, 0, now);
                        }
                        Self::empty_inbox(io, p.index as u32 + 1)?;
                        run.tune = Tune::Delete(ap, PeerIds { ids: [Some(id), first], count: p.index });
                        return self.survey_next(io, dma, now);
                    }
                    Tune::Unmapping(mut ids) => {
                        if p.index != ids.next() || payload.len() != 4 || payload[..2] != [4, 0] {
                            return Err(Error::Protocol);
                        }
                        let id = u16::from_le_bytes([payload[2], payload[3]]);
                        let slot = ids.ids.iter_mut().find(|slot| **slot == Some(id)).ok_or(Error::Protocol)?;
                        *slot = None;
                        if ids.ids.iter().any(Option::is_some) {
                            run.tune = Tune::Unmapping(ids);
                            return self.post(io, dma, Pipe::HttRx, ids.next(), 0, now);
                        }
                        Self::empty_inbox(io, ids.next() as u32)?;
                        self.state = State::PeerReleased(ids.count);
                        self.pending = None;
                        return Ok(());
                    }
                    Tune::Off => {}
                    _ => return Err(Error::Protocol),
                }
                self.receiver.accept(dma, payload)?;
                return self.receive_next(io, dma, now);
            }
            self.rx = p.index + 1;
            if self.survey.is_some() {
                self.survey_rx(n)?;
                if matches!(self.state, State::SurveyDone | State::ChannelStopped) {
                    return Ok(());
                }
                return self.survey_next(io, dma, now);
            }
            if let Some((pipe, i, len)) = self.accept(n)? {
                if matches!(pipe, Pipe::Init) {
                    pipe.check(io)?;
                    pipe.configure(io, dma);
                    self.init_sent = true;
                }
                return self.post(io, dma, pipe, i, len, now);
            }
            if self.radio.ready {
                self.state = State::Ready;
                self.pending = None;
                return Ok(());
            }
        }
        self.post(io, dma, Pipe::Receive, self.rx, 0, now)
    }

    fn accept(&mut self, n: usize) -> Result<Option<(Pipe, usize, usize)>, Error> {
        let header = htc::FrameHeader::decode(&self.frame[..n]).map_err(|_| Error::Protocol)?;
        if header.payload_len as usize + htc::HEADER_SIZE != n {
            return Err(Error::Protocol);
        }
        let event = self
            .htc
            .on_rx(&self.frame[..n])
            .map_err(|_| Error::Protocol)?;
        if self.htc.credits(1) > 1 {
            return Err(Error::Protocol);
        }
        let tx = match (self.rx, event) {
            (1, Event::Ready(info))
                if info.credit_count == 2
                    && info.credit_size == 2184
                    && info.max_endpoints == 22 =>
            {
                self.htc
                    .build_connect_service(htc::SVC_WMI_CONTROL, &mut self.frame)
            }
            (
                2,
                Event::ServiceConnected {
                    service_id: htc::SVC_WMI_CONTROL,
                    endpoint_id: 1,
                    max_msg_size: 2040,
                },
            ) => self
                .htc
                .build_connect_service(htc::SVC_HTT_DATA, &mut self.frame),
            (
                3,
                Event::ServiceConnected {
                    service_id: htc::SVC_HTT_DATA,
                    endpoint_id: 2,
                    max_msg_size: 2000,
                },
            ) => self.htc.build_setup_complete(&mut self.frame),
            (_, Event::TrailerOnly)
                if self.init_sent && header.endpoint_id <= 1 && self.htc.credits(1) == 1 =>
            {
                return Ok(None)
            }
            (
                _,
                Event::Data {
                    endpoint_id: 1,
                    payload,
                },
            ) if self.htc.setup_complete => {
                let (id, mut tlv) = WmiIter::parse(payload).map_err(|_| Error::Protocol)?;
                match id {
                    wmi::WMI_SERVICE_AVAILABLE_EVENTID
                        if !self.init_sent && self.radio.available_reports < 4 => {}
                    wmi::WMI_SERVICE_READY_EVENTID if !self.init_sent => {}
                    wmi::WMI_READY_EVENTID if self.init_sent => {}
                    0x4009 | 0x4022 | 0x3a001 if self.init_sent => {
                        let (tag, first) = tlv
                            .next_tlv()
                            .map_err(|_| Error::Protocol)?
                            .ok_or(Error::Protocol)?;
                        if !matches!(
                            (id, tag, first.len()),
                            (0x4009, 428, 76) | (0x4022, 820, 56) | (0x3a001, 609, 56)
                        ) {
                            return Err(Error::Protocol);
                        }
                        while tlv.next_tlv().map_err(|_| Error::Protocol)?.is_some() {}
                        return Ok(None);
                    }
                    _ => return Err(Error::Protocol),
                }
                self.radio
                    .on_wmi_event(payload)
                    .map_err(|_| Error::Protocol)?;
                if id != wmi::WMI_SERVICE_READY_EVENTID {
                    return Ok(None);
                }
                let info = self.radio.service.ok_or(Error::Protocol)?;
                let len =
                    wmi::build_jr510_init(info, &mut self.cmd).map_err(|_| Error::Protocol)?;
                let size = self
                    .htc
                    .wrap_tx(1, &self.cmd[..len], &mut self.frame)
                    .map_err(|_| Error::Protocol)?;
                return Ok(Some((Pipe::Init, 0, size)));
            }
            _ => return Err(Error::Protocol),
        };
        let len = tx.map_err(|_| Error::Protocol)?;
        self.frame[5] = (self.rx - 1) as u8;
        Ok(Some((Pipe::Control, self.rx - 1, len)))
    }
}
