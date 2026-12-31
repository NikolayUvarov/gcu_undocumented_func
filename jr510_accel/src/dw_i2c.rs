//! Synopsys DesignWare APB I2C master controller for the JLQ JR510's I2C5 at 0x34100000 (100005-MOB-0046).
//! Polled PIO master: validates IC_COMP_TYPE (0x44570140), programs Standard (100 kHz) or Fast (400 kHz) SCL timings
//! (matching sshub.bin's 66.67 MHz timings at VA 0x33046248), runs combined write-then-read transactions with repeated
//! START, and decodes IC_TX_ABRT_SOURCE into explicit faults. No `mind` dependency: tested in tests/jr510_accel_host.rs.
#![allow(dead_code)]

pub const IC_CON: usize = 0x00;
pub const IC_TAR: usize = 0x04;
pub const IC_DATA_CMD: usize = 0x10;
pub const IC_SS_SCL_HCNT: usize = 0x14;
pub const IC_SS_SCL_LCNT: usize = 0x18;
pub const IC_FS_SCL_HCNT: usize = 0x1C;
pub const IC_FS_SCL_LCNT: usize = 0x20;
pub const IC_INTR_STAT: usize = 0x2C;
pub const IC_INTR_MASK: usize = 0x30;
pub const IC_RAW_INTR_STAT: usize = 0x34;
pub const IC_RX_TL: usize = 0x38;
pub const IC_TX_TL: usize = 0x3C;
pub const IC_CLR_INTR: usize = 0x40;
pub const IC_CLR_TX_ABRT: usize = 0x54;
pub const IC_ENABLE: usize = 0x6C;
pub const IC_STATUS: usize = 0x70;
pub const IC_TXFLR: usize = 0x74;
pub const IC_RXFLR: usize = 0x78;
pub const IC_SDA_HOLD: usize = 0x7C;
pub const IC_TX_ABRT_SOURCE: usize = 0x80;
pub const IC_ENABLE_STATUS: usize = 0x9C;
pub const IC_COMP_PARAM_1: usize = 0xF4;
pub const IC_COMP_VERSION: usize = 0xF8;
pub const IC_COMP_TYPE: usize = 0xFC;

/// Register span touched by the driver.
pub const SPAN: usize = IC_COMP_TYPE + 4;
/// Synopsys DesignWare APB I2C component type signature ("DW\x01\x40").
pub const DW_COMP_TYPE: u32 = 0x4457_0140;

/// IC_CON flags: master mode, standard/fast speed, 7-bit addressing, restart enabled, slave disabled.
pub const IC_CON_MASTER: u32 = 1 << 0;
pub const IC_CON_SPEED_STD: u32 = 1 << 1;
pub const IC_CON_SPEED_FAST: u32 = 2 << 1;
pub const IC_CON_RESTART_EN: u32 = 1 << 5;
pub const IC_CON_SLAVE_DISABLE: u32 = 1 << 6;

/// IC_DATA_CMD command bits.
pub const CMD_READ: u32 = 1 << 8;
pub const CMD_STOP: u32 = 1 << 9;
pub const CMD_RESTART: u32 = 1 << 10;

/// IC_RAW_INTR_STAT bits.
pub const RAW_TX_ABRT: u32 = 1 << 6;
pub const RAW_STOP_DET: u32 = 1 << 9;

/// IC_STATUS bits.
pub const STS_ACTIVITY: u32 = 1 << 0;
pub const STS_TFNF: u32 = 1 << 1;
pub const STS_TFE: u32 = 1 << 2;
pub const STS_RFNE: u32 = 1 << 3;
pub const STS_MST_ACTIVITY: u32 = 1 << 5;

/// IC_TX_ABRT_SOURCE bits.
pub const ABRT_7B_ADDR_NOACK: u32 = 1 << 0;
pub const ABRT_TXDATA_NOACK: u32 = 1 << 3;
pub const ABRT_ARB_LOST: u32 = 1 << 12;

/// Poll budget before reporting a timeout.
const POLLS: u32 = 200_000;
/// Enable/disable handshake poll budget.
const ENABLE_POLLS: u32 = 10_000;

/// Low-level MMIO register access for DesignWare I2C.
pub trait RegBus {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
}

/// Abstract 7-bit I2C master transaction interface used by sensor drivers.
pub trait I2cBus {
    type Fault: core::fmt::Debug + Copy + Eq;
    fn transfer(&mut self, addr: u8, write: &[u8], read: &mut [u8]) -> Result<(), Self::Fault>;

    fn write_reg(&mut self, addr: u8, reg: u8, val: u8) -> Result<(), Self::Fault> {
        self.transfer(addr, &[reg, val], &mut [])
    }

    fn read_regs(&mut self, addr: u8, reg: u8, out: &mut [u8]) -> Result<(), Self::Fault> {
        self.transfer(addr, &[reg], out)
    }

    fn read_reg(&mut self, addr: u8, reg: u8) -> Result<u8, Self::Fault> {
        let mut buf = [0u8; 1];
        self.read_regs(addr, reg, &mut buf)?;
        Ok(buf[0])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    Standard100k,
    Fast400k,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    pub speed: Speed,
    pub hcnt: u16,
    pub lcnt: u16,
    pub sda_hold: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// IC_COMP_TYPE reads zero: controller clocks are gated or block is in reset.
    Unclocked,
    /// IC_COMP_TYPE did not match DW_COMP_TYPE (0x44570140).
    BadCompType(u32),
    /// Input clock or requested bus rate is out of supported range.
    BadRate(u32, u32),
    /// 7-bit I2C address above 0x7F.
    BadAddress(u8),
    /// IC_ENABLE_STATUS did not follow IC_ENABLE within budget.
    EnableTimeout(bool),
    /// Slave did not acknowledge its 7-bit address (IC_TX_ABRT_SOURCE).
    AddressNack(u32),
    /// Slave did not acknowledge a transmitted data byte (IC_TX_ABRT_SOURCE).
    DataNack(u32),
    /// Controller lost bus arbitration (IC_TX_ABRT_SOURCE).
    ArbitrationLost(u32),
    /// Controller reported another TX abort reason (IC_TX_ABRT_SOURCE).
    Abort(u32),
    /// FIFO or bus idle poll expired.
    Timeout,
}

/// Computes DesignWare SCL HCNT/LCNT and SDA_HOLD counts for `input_hz` and `bus_hz`.
pub fn compute_timing(input_hz: u32, bus_hz: u32) -> Option<Timing> {
    if input_hz < 1_000_000 || (bus_hz != 100_000 && bus_hz != 400_000) {
        return None;
    }
    // Exact JR510 sshub.bin fast-mode timings for pll_comm_12d (66.67 MHz -> 400 kHz).
    if bus_hz == 400_000 && (66_000_000..=67_000_000).contains(&input_hz) {
        return Some(Timing { speed: Speed::Fast400k, hcnt: 43, lcnt: 111, sda_hold: 21 });
    }
    let period_ticks = (input_hz as u64) / (bus_hz as u64);
    if period_ticks < 24 {
        return None;
    }
    let (speed, high_num, high_den, hold_ns) = match bus_hz {
        400_000 => (Speed::Fast400k, 35u64, 100u64, 300u64),
        _ => (Speed::Standard100k, 45u64, 100u64, 300u64),
    };
    let hcnt = ((period_ticks * high_num) / high_den).saturating_sub(8).clamp(6, 0xFFFF) as u16;
    let lcnt = (period_ticks.saturating_sub((period_ticks * high_num) / high_den)).saturating_sub(1).clamp(8, 0xFFFF) as u16;
    let sda_hold = (((input_hz as u64) * hold_ns) / 1_000_000_000).clamp(1, 0xFFFF) as u16;
    Some(Timing { speed, hcnt, lcnt, sda_hold })
}

pub struct DwI2c<B: RegBus> {
    pub bus: B,
    pub comp_version: u32,
    pub timing: Timing,
}

impl<B: RegBus> DwI2c<B> {
    /// Checks controller identity, disables it, and loads SCL timings for `bus_hz`.
    pub fn start(bus: B, input_hz: u32, bus_hz: u32) -> Result<Self, Fault> {
        let timing = compute_timing(input_hz, bus_hz).ok_or(Fault::BadRate(input_hz, bus_hz))?;
        Self::configure(bus, timing, false)
    }

    // I2C6 uses the counts from the frost loader and retains its SDA hold setting.
    pub fn start_gauge(bus: B) -> Result<Self, Fault> {
        let timing = Timing { speed: Speed::Standard100k, hcnt: 0x60, lcnt: 0x70, sda_hold: 0 };
        Self::configure(bus, timing, true)
    }

    fn configure(mut bus: B, mut timing: Timing, gauge: bool) -> Result<Self, Fault> {
        let comp_type = bus.read(IC_COMP_TYPE);
        if comp_type == 0 {
            return Err(Fault::Unclocked);
        }
        if comp_type != DW_COMP_TYPE {
            return Err(Fault::BadCompType(comp_type));
        }
        if gauge {
            if bus.read(IC_STATUS) & 1 != 0 { return Err(Fault::Timeout); }
            timing.sda_hold = bus.read(IC_SDA_HOLD) as u16;
        }
        let comp_version = bus.read(IC_COMP_VERSION);
        let mut dev = DwI2c { bus, comp_version, timing };
        dev.set_enable(false)?;
        let speed_bits = match timing.speed {
            Speed::Standard100k => IC_CON_SPEED_STD,
            Speed::Fast400k => IC_CON_SPEED_FAST,
        };
        let con = IC_CON_SLAVE_DISABLE | IC_CON_RESTART_EN | speed_bits | IC_CON_MASTER;
        dev.bus.write(IC_CON, con);
        match timing.speed {
            Speed::Standard100k => {
                dev.bus.write(IC_SS_SCL_HCNT, timing.hcnt as u32);
                dev.bus.write(IC_SS_SCL_LCNT, timing.lcnt as u32);
            }
            Speed::Fast400k => {
                dev.bus.write(IC_FS_SCL_HCNT, timing.hcnt as u32);
                dev.bus.write(IC_FS_SCL_LCNT, timing.lcnt as u32);
            }
        }
        if !gauge { dev.bus.write(IC_SDA_HOLD, timing.sda_hold as u32); }
        dev.bus.write(IC_RX_TL, 0);
        dev.bus.write(IC_TX_TL, 0);
        dev.bus.write(IC_INTR_MASK, 0);
        let _ = dev.bus.read(IC_CLR_INTR);
        Ok(dev)
    }

    fn set_enable(&mut self, enable: bool) -> Result<(), Fault> {
        let want = u32::from(enable);
        self.bus.write(IC_ENABLE, want);
        for _ in 0..ENABLE_POLLS {
            if (self.bus.read(IC_ENABLE_STATUS) & 1) == want {
                return Ok(());
            }
        }
        Err(Fault::EnableTimeout(enable))
    }

    fn check_abort(&mut self) -> Result<(), Fault> {
        if self.bus.read(IC_RAW_INTR_STAT) & RAW_TX_ABRT != 0 {
            let src = self.bus.read(IC_TX_ABRT_SOURCE);
            let _ = self.bus.read(IC_CLR_TX_ABRT);
            let _ = self.bus.read(IC_CLR_INTR);
            return Err(classify_abort(src));
        }
        Ok(())
    }

    fn wait_tx_space(&mut self) -> Result<(), Fault> {
        for _ in 0..POLLS {
            self.check_abort()?;
            if self.bus.read(IC_STATUS) & STS_TFNF != 0 {
                return Ok(());
            }
        }
        Err(Fault::Timeout)
    }

    fn wait_rx_byte(&mut self) -> Result<u8, Fault> {
        for _ in 0..POLLS {
            self.check_abort()?;
            if self.bus.read(IC_STATUS) & STS_RFNE != 0 {
                return Ok((self.bus.read(IC_DATA_CMD) & 0xFF) as u8);
            }
        }
        Err(Fault::Timeout)
    }

    fn wait_idle(&mut self) -> Result<(), Fault> {
        for _ in 0..POLLS {
            self.check_abort()?;
            let st = self.bus.read(IC_STATUS);
            if st & STS_TFE != 0 && st & (STS_ACTIVITY | STS_MST_ACTIVITY) == 0 {
                return Ok(());
            }
        }
        Err(Fault::Timeout)
    }

    /// Executes one combined I2C transaction: optional write phase, optional repeated-START read phase, then STOP.
    pub fn transfer(&mut self, addr: u8, write: &[u8], read: &mut [u8]) -> Result<(), Fault> {
        if addr > 0x7F {
            return Err(Fault::BadAddress(addr));
        }
        if write.is_empty() && read.is_empty() {
            return Ok(());
        }
        self.set_enable(false)?;
        self.bus.write(IC_TAR, addr as u32);
        self.set_enable(true)?;
        let _ = self.bus.read(IC_CLR_INTR);

        let res = self.run_phases(write, read);
        res.and(self.set_enable(false))
    }

    fn run_phases(&mut self, write: &[u8], read: &mut [u8]) -> Result<(), Fault> {
        for (i, &b) in write.iter().enumerate() {
            self.wait_tx_space()?;
            let mut cmd = b as u32;
            if i + 1 == write.len() && read.is_empty() {
                cmd |= CMD_STOP;
            }
            self.bus.write(IC_DATA_CMD, cmd);
        }
        for i in 0..read.len() {
            self.wait_tx_space()?;
            let mut cmd = CMD_READ;
            if i == 0 && !write.is_empty() {
                cmd |= CMD_RESTART;
            }
            if i + 1 == read.len() {
                cmd |= CMD_STOP;
            }
            self.bus.write(IC_DATA_CMD, cmd);
            read[i] = self.wait_rx_byte()?;
        }
        self.wait_idle()
    }
}

fn classify_abort(src: u32) -> Fault {
    if src & ABRT_ARB_LOST != 0 {
        Fault::ArbitrationLost(src)
    } else if src & ABRT_7B_ADDR_NOACK != 0 {
        Fault::AddressNack(src)
    } else if src & ABRT_TXDATA_NOACK != 0 {
        Fault::DataNack(src)
    } else {
        Fault::Abort(src)
    }
}

impl<B: RegBus> I2cBus for DwI2c<B> {
    type Fault = Fault;
    fn transfer(&mut self, addr: u8, write: &[u8], read: &mut [u8]) -> Result<(), Fault> {
        DwI2c::transfer(self, addr, write, read)
    }
}
