//! Transfers of any length on a DesignWare I2C master (100006-DRV-0159), over jr510_accel's register set and faults
//! (jr510_accel/src/dw_i2c.rs, 100005-MOB-0046). Commands go into the TX FIFO ahead of the bytes coming back, up to the
//! FIFOs' depths from IC_COMP_PARAM_1, so the master never finds its FIFO empty in the middle of a message, whether or
//! not the block holds the bus then (IC_EMPTYFIFO_HOLD_MASTER_EN, which no register shows): a HID report or descriptor
//! is read whole in one transaction. Polled; a budget of reads without progress ends a step. No `mind` here:
//! tests/i2c_hid_host.rs.
#![allow(dead_code)]

use crate::dw_i2c::{RegBus, Fault, Timing, Speed, CMD_READ, CMD_RESTART, CMD_STOP, IC_CLR_INTR, IC_CLR_TX_ABRT,
    IC_DATA_CMD, IC_ENABLE, IC_ENABLE_STATUS, IC_FS_SCL_HCNT, IC_FS_SCL_LCNT, IC_RAW_INTR_STAT, IC_RXFLR, IC_SDA_HOLD,
    IC_SS_SCL_HCNT, IC_SS_SCL_LCNT, IC_STATUS, IC_TAR, IC_TXFLR, IC_TX_ABRT_SOURCE, RAW_TX_ABRT, STS_ACTIVITY,
    STS_MST_ACTIVITY, STS_TFE, ABRT_7B_ADDR_NOACK, ABRT_ARB_LOST, ABRT_TXDATA_NOACK};

/// Reads of the controller without progress before a step is given up.
pub const POLLS: u32 = 200_000;
const ENABLE_POLLS: u32 = 10_000;

/// The FIFOs' depths (TX, RX) from IC_COMP_PARAM_1 (bits 23:16 and 15:8, each the depth less one); 8 each when the
/// register reads 0 (a block built without it).
pub fn depths(param1: u32) -> (u32, u32) {
    if param1 == 0 || param1 == u32::MAX { return (8, 8); }
    ((param1 >> 16 & 0xFF) + 1, (param1 >> 8 & 0xFF) + 1)
}

/// The SCL counts and SDA hold the firmware's tables give (ACPI's SSCN/FMCN: HCNT, LCNT, hold), in place of computed ones.
pub fn load_timing(bus: &mut impl RegBus, timing: Timing) {
    match timing.speed {
        Speed::Standard100k => { bus.write(IC_SS_SCL_HCNT, timing.hcnt as u32); bus.write(IC_SS_SCL_LCNT, timing.lcnt as u32); }
        Speed::Fast400k => { bus.write(IC_FS_SCL_HCNT, timing.hcnt as u32); bus.write(IC_FS_SCL_LCNT, timing.lcnt as u32); }
    }
    bus.write(IC_SDA_HOLD, timing.sda_hold as u32);
}

/// Fast mode's counts as Linux's i2c-designware computes them for Broxton-class LPSS functions (v6.12: tHIGH 600 ns
/// plus SDA's fall of 171 ns, less 3; tLOW 1300 ns plus SCL's fall of 208 ns, less 1; SDA hold 42 ns, rounded up).
pub fn fast_counts(clock_hz: u32) -> Timing {
    let counts = |ns: u64| (clock_hz as u64 * ns + 500_000_000) / 1_000_000_000;
    let hcnt = counts(600 + 171).saturating_sub(3).clamp(6, 0xFFFF) as u16;
    let lcnt = counts(1300 + 208).saturating_sub(1).clamp(8, 0xFFFF) as u16;
    let sda_hold = ((clock_hz as u64 * 42).div_ceil(1_000_000_000)).clamp(1, 0xFFFF) as u16;
    Timing { speed: Speed::Fast400k, hcnt, lcnt, sda_hold }
}

fn abort(source: u32) -> Fault {
    if source & ABRT_ARB_LOST != 0 { Fault::ArbitrationLost(source) }
    else if source & ABRT_7B_ADDR_NOACK != 0 { Fault::AddressNack(source) }
    else if source & ABRT_TXDATA_NOACK != 0 { Fault::DataNack(source) }
    else { Fault::Abort(source) }
}

fn enable(bus: &mut impl RegBus, on: bool) -> Result<(), Fault> {
    bus.write(IC_ENABLE, on as u32);
    for _ in 0..ENABLE_POLLS { if bus.read(IC_ENABLE_STATUS) & 1 == on as u32 { return Ok(()); } }
    Err(Fault::EnableTimeout(on))
}

fn aborted(bus: &mut impl RegBus) -> Result<(), Fault> {
    if bus.read(IC_RAW_INTR_STAT) & RAW_TX_ABRT == 0 { return Ok(()); }
    let source = bus.read(IC_TX_ABRT_SOURCE);
    let _ = bus.read(IC_CLR_TX_ABRT);
    let _ = bus.read(IC_CLR_INTR);
    Err(abort(source))
}

/// One transaction with the device at `address`: START, `write`'s bytes, then, when `read` is not empty, a repeated
/// START and `read.len()` bytes, then STOP. Both empty: nothing is sent. The controller is left disabled.
pub fn transfer(bus: &mut impl RegBus, (tx_depth, rx_depth): (u32, u32), address: u8, write: &[u8], read: &mut [u8]) -> Result<(), Fault> {
    if address > 0x7F { return Err(Fault::BadAddress(address)); }
    if write.is_empty() && read.is_empty() { return Ok(()); }
    enable(bus, false)?;
    bus.write(IC_TAR, address as u32);
    enable(bus, true)?;
    let _ = bus.read(IC_CLR_INTR);
    let result = run(bus, (tx_depth, rx_depth), write, read);
    let off = enable(bus, false);
    result.and(off)
}

fn run(bus: &mut impl RegBus, (tx_depth, rx_depth): (u32, u32), write: &[u8], read: &mut [u8]) -> Result<(), Fault> {
    let total = write.len() + read.len();
    let (mut sent, mut got, mut idle) = (0usize, 0usize, 0u32);
    while got < read.len() || sent < total {
        aborted(bus)?;
        let mut moved = false;
        while got < read.len() && bus.read(IC_RXFLR) > 0 { read[got] = bus.read(IC_DATA_CMD) as u8; got += 1; moved = true; }
        let mut queued = bus.read(IC_TXFLR);
        while sent < total && queued < tx_depth {
            // Reads asked for and not yet taken must fit the RX FIFO.
            if sent >= write.len() && (sent - write.len()) - got >= rx_depth as usize { break; }
            let mut command = if sent < write.len() { write[sent] as u32 } else { CMD_READ | if sent == write.len() && !write.is_empty() { CMD_RESTART } else { 0 } };
            if sent + 1 == total { command |= CMD_STOP; }
            bus.write(IC_DATA_CMD, command);
            sent += 1; queued += 1; moved = true;
        }
        if moved { idle = 0; } else { idle += 1; if idle > POLLS { return Err(Fault::Timeout); } }
    }
    for _ in 0..POLLS {
        aborted(bus)?;
        let status = bus.read(IC_STATUS);
        if status & STS_TFE != 0 && status & (STS_ACTIVITY | STS_MST_ACTIVITY) == 0 { return aborted(bus); }
    }
    Err(Fault::Timeout)
}
