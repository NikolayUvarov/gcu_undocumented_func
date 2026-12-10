// A board's Synopsys DWC3 put in host mode before its xHCI is started (205-DRV-0136: the A733's, for Effector's cable).
// The steps are those Linux v7.0's drivers/usb/dwc3/core.c takes at probe for a host, written from its register
// descriptions; its clocks, resets, PHYs and power are init's. No kernel here: tests/usb_dwc3_host.rs.

/// The core's window, a clock and the log: the DWC3 node's range, the xHCI's registers at 0 and the globals at 0xC100.
pub trait Registers {
    fn len(&self) -> usize;
    fn read32(&self, offset: usize) -> u32;
    fn write32(&self, offset: usize, value: u32);
    /// Microseconds on a monotonic clock.
    fn now_us(&self) -> u64;
    /// Waits about `us` microseconds.
    fn pause_us(&self, us: u64);
    fn say(&self, line: core::fmt::Arguments);
}

// Global registers (core.h).
pub const GCTL: usize = 0xC110;
pub const GSTS: usize = 0xC118;
pub const GSNPSID: usize = 0xC120;
pub const GHWPARAMS0: usize = 0xC140;
pub const GHWPARAMS1: usize = 0xC144;
pub const GHWPARAMS3: usize = 0xC14C;
pub const VER_NUMBER: usize = 0xC1A0;
pub const fn gusb2phycfg(port: usize) -> usize { 0xC200 + 4 * port }
pub const fn gusb3pipectl(port: usize) -> usize { 0xC2C0 + 4 * port }
pub const GUCTL3: usize = 0xC60C;
pub const DCTL: usize = 0xC704;
/// The window must hold every register written here.
pub const WINDOW_LEAST: usize = DCTL + 4;

// GCTL: the port capability direction (1 host, 2 device, 3 OTG) and the bits core_setup_global_control sets.
pub const PRTCAP_MASK: u32 = 3 << 12;
pub const PRTCAP_HOST: u32 = 1;
pub const PRTCAP_DEVICE: u32 = 2;
pub const PRTCAP_OTG: u32 = 3;
pub const U2RSTECN: u32 = 1 << 16;
pub const SOFITPSYNC: u32 = 1 << 10;
pub const SCALEDOWN_MASK: u32 = 3 << 4;
pub const DISSCRAMBLE: u32 = 1 << 3;
pub const DSBLCLKGTNG: u32 = 1 << 0;
// GSTS's current mode (0 device, 1 host); GHWPARAMS0's mode (0 device only, 1 host only, 2 dual-role); GHWPARAMS1's
// power options (1 clock gating).
pub const CURMOD_HOST: u32 = 1;
pub const MODE_GADGET: u32 = 0;
pub const MODE_HOST: u32 = 1;
const PWROPT_NO: u32 = 0;
const PWROPT_CLK: u32 = 1;
// The PHY words: suspend enables, and the USB 3 PHY's UX_EXIT_PX.
pub const U2_SUSPHY: u32 = 1 << 6;
pub const U3_SUSPHY: u32 = 1 << 17;
pub const UX_EXIT_PX: u32 = 1 << 27;
// GUCTL3's USB 2.0 internal retry disable; DCTL's core soft reset, run/stop and link state change request.
pub const USB20_RETRY_DISABLE: u32 = 1 << 16;
pub const CSFTRST: u32 = 1 << 30;
pub const RUN_STOP: u32 = 1 << 31;
const ULSTCHNGREQ_MASK: u32 = 0xF << 5;

// The IP by GSNPSID's high half; DWC_usb31 and later give their version in VER_NUMBER.
pub const DWC3_IP: u32 = 0x5533;
pub const DWC31_IP: u32 = 0x3331;
pub const DWC32_IP: u32 = 0x3332;
const DWC4_IP: u32 = 0x3430;

/// The most a soft reset or the mode change is waited for (Linux: 200 ms at most); the USB ports' bounds (core.h).
pub const RESET_LIMIT_US: u64 = 250_000;
pub const MODE_LIMIT_US: u64 = 50_000;
const USB2_PORTS_MAX: usize = 15;
const USB3_PORTS_MAX: usize = 16;

/// Whether init's arguments name a DWC3 node: its compatible word, `snps,dwc3`.
pub fn named(args: &str) -> bool { args.split_ascii_whitespace().any(|word| word == "snps,dwc3") }

/// The xHCI started by `start`, on a DWC3 in host mode first when `dwc3`: without it, nothing in the window is touched.
/// A core that is not put in host mode leaves the xHCI unstarted (None).
pub fn before_xhci<R: Registers, T>(dwc3: bool, registers: R, start: impl FnOnce(R) -> Option<T>) -> Option<T> {
    if dwc3 && host_mode(&registers).is_err() { return None; }
    start(registers)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal { Window, NotDwc3, DeviceOnly, ResetNeverEnded }

#[derive(Clone, Copy)]
struct Ip { ip: u32, revision: u32 }
impl Ip {
    fn is(&self, ip: u32) -> bool { self.ip == ip }
    fn within(&self, ip: u32, from: u32, to: u32) -> bool { self.ip == ip && self.revision >= from && self.revision <= to }
}

fn mode_name(prtcap: u32) -> &'static str { match prtcap { PRTCAP_HOST => "HOST", PRTCAP_DEVICE => "DEVICE", PRTCAP_OTG => "OTG", _ => "NO" } }

/// Puts the core in host mode: Linux's dwc3_phy_setup, dwc3_core_soft_reset, dwc3_core_setup_global_control and
/// dwc3_set_prtcap, in that order. Each step's outcome is said; a refusal writes nothing after it.
pub fn host_mode<R: Registers>(r: &R) -> Result<(), Refusal> {
    if r.len() < WINDOW_LEAST {
        r.say(format_args!("[USB] DWC3: THE WINDOW IS {:#X} BYTES, ITS GLOBALS NEED {:#X}: NOTHING READ OR WRITTEN, THE XHCI NOT STARTED", r.len(), WINDOW_LEAST));
        return Err(Refusal::Window);
    }
    // What the firmware left, read before any write.
    let (id, gctl, gsts) = (r.read32(GSNPSID), r.read32(GCTL), r.read32(GSTS));
    let (u2, u3) = (r.read32(gusb2phycfg(0)), r.read32(gusb3pipectl(0)));
    let (hw0, hw1, hw3) = (r.read32(GHWPARAMS0), r.read32(GHWPARAMS1), r.read32(GHWPARAMS3));
    let ip = match id >> 16 { DWC3_IP => Some(DWC3_IP), DWC31_IP => Some(DWC31_IP), DWC32_IP | DWC4_IP => Some(DWC32_IP), _ => None };
    let revision = match ip { Some(DWC3_IP) => id, Some(_) => r.read32(VER_NUMBER), None => 0 };
    let prtcap = (gctl & PRTCAP_MASK) >> 12;
    r.say(format_args!("[USB] DWC3: AS THE FIRMWARE LEFT IT: GSNPSID {:08X}, VERSION {:08X}, GCTL {:08X} ({} MODE), GSTS {:08X}, GUSB2PHYCFG(0) {:08X}, GUSB3PIPECTL(0) {:08X}, GHWPARAMS0 {:08X}, GHWPARAMS1 {:08X}, GHWPARAMS3 {:08X}",
        id, revision, gctl, mode_name(prtcap), gsts, u2, u3, hw0, hw1, hw3));
    // dwc3_core_is_valid: a core whose clock or reset is off reads no ID.
    let Some(ip) = ip else {
        r.say(format_args!("[USB] DWC3: NO DWC3 ID IN GSNPSID: ITS CLOCK, RESET OR POWER MAY BE OFF; NOTHING WRITTEN, THE XHCI NOT STARTED"));
        return Err(Refusal::NotDwc3);
    };
    let ip = Ip { ip, revision };
    let hw_mode = hw0 & 3;
    if hw_mode == MODE_GADGET {
        r.say(format_args!("[USB] DWC3: A DEVICE-ONLY CORE (GHWPARAMS0 MODE 0): NOTHING WRITTEN, THE XHCI NOT STARTED"));
        return Err(Refusal::DeviceOnly);
    }
    let (usb2, usb3) = if hw_mode == MODE_HOST { ports(r) } else { (1, 1) };
    // dwc3_ss_phy_setup and dwc3_hs_phy_setup: UX_EXIT_PX and the suspend enables cleared; the rest as the firmware left
    // it (Linux changes it only for the board tree's quirks).
    for port in 0..usb3 { let at = gusb3pipectl(port); r.write32(at, r.read32(at) & !(UX_EXIT_PX | U3_SUSPHY)); }
    for port in 0..usb2 { let at = gusb2phycfg(port); r.write32(at, r.read32(at) & !U2_SUSPHY); }
    // dwc3_core_soft_reset: a core the firmware did not leave a host is reset first; the xHCI's own reset does the rest.
    let reset = if prtcap == PRTCAP_HOST { None } else { Some(soft_reset(r, ip)?) };
    // dwc3_core_setup_global_control.
    let mut value = r.read32(GCTL) & !SCALEDOWN_MASK;
    let power = (hw1 >> 24) & 3;
    if power == PWROPT_CLK {
        if ip.within(DWC3_IP, 0x5533_210A, 0x5533_250A) { value |= DSBLCLKGTNG | SOFITPSYNC; } else { value &= !DSBLCLKGTNG; }
    }
    if power != PWROPT_NO && ip.within(DWC31_IP, 0x3230_302A, 0x3230_302A) { value |= DSBLCLKGTNG; }
    value &= !DISSCRAMBLE;
    if ip.is(DWC3_IP) && ip.revision < 0x5533_190A { value |= U2RSTECN; }
    r.write32(GCTL, value);
    // dwc3_set_prtcap: host.
    r.write32(GCTL, r.read32(GCTL) & !PRTCAP_MASK | PRTCAP_HOST << 12);
    // dwc3_core_init: DWC_usb31 1.70a to 1.80a keep retrying a NAKing endpoint unless the USB 2.0 internal retry is off.
    if ip.within(DWC31_IP, 0x3137_302A, 0x3138_302A) { r.write32(GUCTL3, r.read32(GUCTL3) | USB20_RETRY_DISABLE); }
    // GSTS's current mode follows; Linux does not wait for it, so a core that does not show it still gets its xHCI started.
    let since = r.now_us();
    let shown = wait(r, MODE_LIMIT_US, || r.read32(GSTS) & 3 == CURMOD_HOST);
    let waited = r.now_us().saturating_sub(since);
    r.say(format_args!("[USB] DWC3: HOST MODE: GCTL {:08X}, GSTS {:08X}, GUSB2PHYCFG(0) {:08X}, GUSB3PIPECTL(0) {:08X}, {} USB 2 AND {} USB 3 PHY WORDS SET; {}; {}",
        r.read32(GCTL), r.read32(GSTS), r.read32(gusb2phycfg(0)), r.read32(gusb3pipectl(0)), usb2, usb3, FmtReset(reset), FmtMode(shown, waited)));
    Ok(())
}

// The soft reset's outcome for the log.
struct FmtReset(Option<u64>);
impl core::fmt::Display for FmtReset {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self.0 { Some(us) => write!(f, "CORE SOFT RESET DONE IN {} US", us), None => write!(f, "NO CORE SOFT RESET, THE FIRMWARE LEFT IT A HOST") }
    }
}
// GSTS's current mode for the log.
struct FmtMode(bool, u64);
impl core::fmt::Display for FmtMode {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        if self.0 { write!(f, "GSTS SHOWS HOST AFTER {} US", self.1) } else { write!(f, "GSTS DOES NOT SHOW HOST AFTER {} US: THE XHCI STARTED ALL THE SAME", self.1) }
    }
}

// DCTL.CSFTRST with run/stop and the link state request cleared, until it clears itself; the microseconds it took.
fn soft_reset<R: Registers>(r: &R, ip: Ip) -> Result<u64, Refusal> {
    let since = r.now_us();
    r.write32(DCTL, (r.read32(DCTL) | CSFTRST) & !RUN_STOP & !ULSTCHNGREQ_MASK);
    if !wait(r, RESET_LIMIT_US, || r.read32(DCTL) & CSFTRST == 0) {
        r.say(format_args!("[USB] DWC3: THE CORE SOFT RESET DID NOT END IN {} MS (DCTL {:08X}, GSTS {:08X}): NOTHING MORE WRITTEN, THE XHCI NOT STARTED",
            RESET_LIMIT_US / 1_000, r.read32(DCTL), r.read32(GSTS)));
        return Err(Refusal::ResetNeverEnded);
    }
    let took = r.now_us().saturating_sub(since);
    // DWC_usb31 1.80a and earlier: 50 ms before the PHY's domain is touched again.
    if ip.within(DWC31_IP, 0, 0x3138_302A) { r.pause_us(50_000); }
    Ok(took)
}

// Polls `done` until `limit_us` has passed: every microsecond for the first millisecond, then every millisecond.
fn wait<R: Registers>(r: &R, limit_us: u64, mut done: impl FnMut() -> bool) -> bool {
    let since = r.now_us();
    loop {
        if done() { return true; }
        let waited = r.now_us().saturating_sub(since);
        if waited >= limit_us { return false; }
        r.pause_us(if waited < 1_000 { 1 } else { 1_000 });
    }
}

// A host-only core's ports by the xHCI's Supported Protocol capabilities, as dwc3_get_num_ports counts them.
fn ports<R: Registers>(r: &R) -> (usize, usize) {
    let (mut usb2, mut usb3) = (0usize, 0usize);
    let mut at = ((r.read32(0x10) >> 16) as usize) << 2;
    for _ in 0..64 {
        if at == 0 || at + 12 > r.len() { break; }
        let head = r.read32(at);
        if head & 0xFF == 2 {
            let count = ((r.read32(at + 8) >> 8) & 0xFF) as usize;
            match head >> 24 { 3 => usb3 += count, major if major <= 2 => usb2 += count, _ => {} }
        }
        let next = ((head >> 8) & 0xFF) as usize;
        at = if next == 0 { 0 } else { at + 4 * next };
    }
    (usb2.min(USB2_PORTS_MAX), usb3.min(USB3_PORTS_MAX))
}
