//! Host tests for `jr510_accel` (100005-MOB-0046): register-level Synopsys DesignWare APB I2C model, Silan SC7A20
//! (0x18) and MiraMEMS DA215S (0x27) slave models, mount matrix validation, argument parsing, and integer orientation
//! classifier with flat hold, angular hysteresis, debounce, and rotation lock.
//! Host models are not phone evidence (MC-12.1, MC-12.2).
#![allow(dead_code)]

#[path = "../jr510_accel/src/dw_i2c.rs"]
mod dw_i2c;
#[path = "../jr510_accel/src/chip.rs"]
mod chip;
#[path = "../jr510_accel/src/orient.rs"]
mod orient;
#[path = "../jr510_accel/src/args.rs"]
mod args;

use std::collections::{HashMap, VecDeque};

use chip::{
    Accel, AccelFault, ChipKind, MountMatrix, Sample, DA215S_ADDR, DA215S_CHIP_ID,
    DA215S_MODE_NORMAL, DA215S_ODR_31HZ_XYZ, DA215S_RANGE_8G_14B, DA215S_REG_CHIP_ID,
    DA215S_REG_MODE_BW, DA215S_REG_ODR_AXIS, DA215S_REG_RES_RANGE, DA215S_REG_SPI_CFG,
    DA215S_SOFT_RESET, SC7A20_ADDR, SC7A20_CTRL1_25HZ_XYZ, SC7A20_CTRL4_BDU_4G_HR,
    SC7A20_REG_CTRL1, SC7A20_REG_CTRL4, SC7A20_REG_FIFO_CTRL, SC7A20_REG_WHO_AM_I, SC7A20_WHO_AM_I,
};
use dw_i2c::{
    compute_timing, DwI2c, Fault, I2cBus, RegBus, Speed, ABRT_7B_ADDR_NOACK, ABRT_ARB_LOST,
    ABRT_TXDATA_NOACK, CMD_READ, CMD_RESTART, CMD_STOP, DW_COMP_TYPE, IC_CLR_INTR, IC_CLR_TX_ABRT,
    IC_COMP_TYPE, IC_COMP_VERSION, IC_CON, IC_DATA_CMD, IC_ENABLE, IC_ENABLE_STATUS,
    IC_FS_SCL_HCNT, IC_FS_SCL_LCNT, IC_INTR_MASK, IC_RAW_INTR_STAT, IC_RX_TL, IC_SDA_HOLD,
    IC_SS_SCL_HCNT, IC_SS_SCL_LCNT, IC_STATUS, IC_TAR, IC_TX_ABRT_SOURCE, IC_TX_TL, RAW_TX_ABRT,
    STS_RFNE, STS_TFE, STS_TFNF,
};
use orient::{Classifier, Config, Orientation};

// ---- Slave device models -------------------------------------------------------------------------------------------

trait I2cSlave {
    fn write_bytes(&mut self, bytes: &[u8]) -> bool;
    fn read_byte(&mut self) -> u8;
}

struct Sc7a20Model {
    regs: [u8; 256],
    reg_ptr: u8,
    auto_inc: bool,
    nack_data: bool,
    writes: Vec<(u8, u8)>,
}

impl Sc7a20Model {
    fn new() -> Self {
        let mut regs = [0u8; 256];
        regs[SC7A20_REG_WHO_AM_I as usize] = SC7A20_WHO_AM_I;
        Self { regs, reg_ptr: 0, auto_inc: false, nack_data: false, writes: Vec::new() }
    }

    fn set_xyz_mg(&mut self, x_mg: i32, y_mg: i32, z_mg: i32) {
        // ±4g high-res 12-bit left-justified: 512 LSB/g, shifted left by 4.
        let encode = |mg: i32| -> [u8; 2] {
            let counts = ((mg * 512) / 1000).clamp(-2048, 2047) as i16;
            (counts << 4).to_le_bytes()
        };
        let xb = encode(x_mg);
        let yb = encode(y_mg);
        let zb = encode(z_mg);
        self.regs[0x28] = xb[0];
        self.regs[0x29] = xb[1];
        self.regs[0x2A] = yb[0];
        self.regs[0x2B] = yb[1];
        self.regs[0x2C] = zb[0];
        self.regs[0x2D] = zb[1];
    }
}

impl I2cSlave for Sc7a20Model {
    fn write_bytes(&mut self, bytes: &[u8]) -> bool {
        if self.nack_data {
            return false;
        }
        if bytes.is_empty() {
            return true;
        }
        self.auto_inc = (bytes[0] & 0x80) != 0;
        self.reg_ptr = bytes[0] & 0x7F;
        for &b in &bytes[1..] {
            self.regs[self.reg_ptr as usize] = b;
            self.writes.push((self.reg_ptr, b));
            if self.auto_inc {
                self.reg_ptr = self.reg_ptr.wrapping_add(1);
            }
        }
        true
    }

    fn read_byte(&mut self) -> u8 {
        let v = self.regs[self.reg_ptr as usize];
        if self.auto_inc {
            self.reg_ptr = self.reg_ptr.wrapping_add(1);
        }
        v
    }
}

struct Da215sModel {
    regs: [u8; 256],
    reg_ptr: u8,
    soft_resets: u32,
}

impl Da215sModel {
    fn new() -> Self {
        let mut regs = [0u8; 256];
        regs[DA215S_REG_CHIP_ID as usize] = DA215S_CHIP_ID;
        Self { regs, reg_ptr: 0, soft_resets: 0 }
    }

    fn set_xyz_mg(&mut self, x_mg: i32, y_mg: i32, z_mg: i32) {
        // ±8g 14-bit left-justified: 1024 LSB/g, shifted left by 2.
        let encode = |mg: i32| -> [u8; 2] {
            let counts = ((mg * 1024) / 1000).clamp(-8192, 8191) as i16;
            (counts << 2).to_le_bytes()
        };
        let xb = encode(x_mg);
        let yb = encode(y_mg);
        let zb = encode(z_mg);
        self.regs[0x02] = xb[0];
        self.regs[0x03] = xb[1];
        self.regs[0x04] = yb[0];
        self.regs[0x05] = yb[1];
        self.regs[0x06] = zb[0];
        self.regs[0x07] = zb[1];
    }
}

impl I2cSlave for Da215sModel {
    fn write_bytes(&mut self, bytes: &[u8]) -> bool {
        if bytes.is_empty() {
            return true;
        }
        self.reg_ptr = bytes[0];
        for &b in &bytes[1..] {
            if self.reg_ptr == DA215S_REG_SPI_CFG && b == DA215S_SOFT_RESET {
                self.soft_resets += 1;
            }
            self.regs[self.reg_ptr as usize] = b;
            self.reg_ptr = self.reg_ptr.wrapping_add(1);
        }
        true
    }

    fn read_byte(&mut self) -> u8 {
        let v = self.regs[self.reg_ptr as usize];
        self.reg_ptr = self.reg_ptr.wrapping_add(1);
        v
    }
}

// ---- DesignWare APB I2C controller model ---------------------------------------------------------------------------

struct DwModel {
    comp_type: u32,
    comp_version: u32,
    con: u32,
    tar: u32,
    ss_hcnt: u32,
    ss_lcnt: u32,
    fs_hcnt: u32,
    fs_lcnt: u32,
    sda_hold: u32,
    rx_tl: u32,
    tx_tl: u32,
    intr_mask: u32,
    enable: u32,
    enable_status: u32,
    raw_intr: u32,
    tx_abrt_src: u32,
    rx_fifo: VecDeque<u8>,
    tx_buf: Vec<u8>,
    slaves: HashMap<u8, Box<dyn I2cSlave>>,
    // Fault injection knobs.
    stuck_enable: bool,
    stuck_disable: bool,
    inject_arb_lost: bool,
    stall_rx: bool,
    saw_restart: bool,
}

impl DwModel {
    fn new() -> Self {
        Self {
            comp_type: DW_COMP_TYPE,
            comp_version: 0x3230_322A,
            con: 0,
            tar: 0,
            ss_hcnt: 0,
            ss_lcnt: 0,
            fs_hcnt: 0,
            fs_lcnt: 0,
            sda_hold: 0,
            rx_tl: 0,
            tx_tl: 0,
            intr_mask: 0,
            enable: 0,
            enable_status: 0,
            raw_intr: 0,
            tx_abrt_src: 0,
            rx_fifo: VecDeque::new(),
            tx_buf: Vec::new(),
            slaves: HashMap::new(),
            stuck_enable: false,
            stuck_disable: false,
            inject_arb_lost: false,
            stall_rx: false,
            saw_restart: false,
        }
    }

    fn attach(&mut self, addr: u8, slave: Box<dyn I2cSlave>) {
        self.slaves.insert(addr, slave);
    }

    fn flush_write_phase(&mut self) -> bool {
        if self.tx_buf.is_empty() {
            return true;
        }
        let addr = (self.tar & 0x7F) as u8;
        let bytes = std::mem::take(&mut self.tx_buf);
        let Some(slave) = self.slaves.get_mut(&addr) else {
            self.raw_intr |= RAW_TX_ABRT;
            self.tx_abrt_src |= ABRT_7B_ADDR_NOACK;
            return false;
        };
        if !slave.write_bytes(&bytes) {
            self.raw_intr |= RAW_TX_ABRT;
            self.tx_abrt_src |= ABRT_TXDATA_NOACK;
            return false;
        }
        true
    }
}

impl RegBus for DwModel {
    fn read(&mut self, offset: usize) -> u32 {
        match offset {
            IC_CON => self.con,
            IC_TAR => self.tar,
            IC_DATA_CMD => self.rx_fifo.pop_front().unwrap_or(0) as u32,
            IC_SS_SCL_HCNT => self.ss_hcnt,
            IC_SS_SCL_LCNT => self.ss_lcnt,
            IC_FS_SCL_HCNT => self.fs_hcnt,
            IC_FS_SCL_LCNT => self.fs_lcnt,
            IC_INTR_MASK => self.intr_mask,
            IC_RAW_INTR_STAT => self.raw_intr,
            IC_RX_TL => self.rx_tl,
            IC_TX_TL => self.tx_tl,
            IC_CLR_INTR | IC_CLR_TX_ABRT => {
                self.raw_intr = 0;
                self.tx_abrt_src = 0;
                0
            }
            IC_ENABLE => self.enable,
            IC_STATUS => {
                let mut st = STS_TFNF | STS_TFE;
                if !self.rx_fifo.is_empty() && !self.stall_rx {
                    st |= STS_RFNE;
                }
                st
            }
            IC_SDA_HOLD => self.sda_hold,
            IC_TX_ABRT_SOURCE => self.tx_abrt_src,
            IC_ENABLE_STATUS => self.enable_status,
            IC_COMP_VERSION => self.comp_version,
            IC_COMP_TYPE => self.comp_type,
            _ => 0,
        }
    }

    fn write(&mut self, offset: usize, value: u32) {
        match offset {
            IC_CON => self.con = value,
            IC_TAR => self.tar = value,
            IC_SS_SCL_HCNT => self.ss_hcnt = value,
            IC_SS_SCL_LCNT => self.ss_lcnt = value,
            IC_FS_SCL_HCNT => self.fs_hcnt = value,
            IC_FS_SCL_LCNT => self.fs_lcnt = value,
            IC_INTR_MASK => self.intr_mask = value,
            IC_RX_TL => self.rx_tl = value,
            IC_TX_TL => self.tx_tl = value,
            IC_SDA_HOLD => self.sda_hold = value,
            IC_ENABLE => {
                self.enable = value & 1;
                if !self.stuck_enable && !(self.stuck_disable && self.enable == 0) {
                    self.enable_status = self.enable;
                }
                if self.enable == 0 {
                    self.tx_buf.clear();
                    self.rx_fifo.clear();
                }
            }
            IC_DATA_CMD => {
                if self.enable_status == 0 {
                    return;
                }
                if self.inject_arb_lost {
                    self.raw_intr |= RAW_TX_ABRT;
                    self.tx_abrt_src |= ABRT_ARB_LOST;
                    return;
                }
                if value & CMD_RESTART != 0 {
                    self.saw_restart = true;
                }
                if value & CMD_READ != 0 {
                    if !self.flush_write_phase() {
                        return;
                    }
                    let addr = (self.tar & 0x7F) as u8;
                    let Some(slave) = self.slaves.get_mut(&addr) else {
                        self.raw_intr |= RAW_TX_ABRT;
                        self.tx_abrt_src |= ABRT_7B_ADDR_NOACK;
                        return;
                    };
                    self.rx_fifo.push_back(slave.read_byte());
                } else {
                    self.tx_buf.push((value & 0xFF) as u8);
                    if value & CMD_STOP != 0 {
                        let _ = self.flush_write_phase();
                    }
                }
            }
            _ => {}
        }
    }
}

#[path = "../jr510_gauge/src/reading.rs"]
mod gauge;

struct GaugeChip {
    reply: VecDeque<u8>,
    charge: Option<u16>,
}

impl I2cSlave for GaugeChip {
    fn write_bytes(&mut self, bytes: &[u8]) -> bool {
        assert!(self.reply.is_empty());
        let value = match bytes {
            [4] => 3800,
            [0x1c] => match self.charge { Some(n) => n, None => return false },
            _ => panic!("unexpected gauge command"),
        };
        self.reply.extend(value.to_le_bytes());
        true
    }

    fn read_byte(&mut self) -> u8 { self.reply.pop_front().expect("only one word per command") }
}

struct GaugeTrace {
    commands: Vec<u32>,
    model: DwModel,
}

impl RegBus for GaugeTrace {
    fn read(&mut self, at: usize) -> u32 { self.model.read(at) }
    fn write(&mut self, at: usize, value: u32) {
        if at == IC_DATA_CMD { self.commands.push(value); }
        self.model.write(at, value);
    }
}

// A synthetic 19.2 MHz input exercises standard mode, without assuming the phone's actual source clock.
#[test]
fn gauge_uses_two_smbus_words_and_recovers_after_a_nack() {
    let mut trace = GaugeTrace { commands: Vec::new(), model: DwModel::new() };
    let chip = |charge| Box::new(GaugeChip { reply: VecDeque::new(), charge });
    trace.model.attach(0x55, chip(Some(69)));
    let mut bus = DwI2c::start_gauge(trace).unwrap();
    assert_eq!((bus.timing.hcnt, bus.timing.lcnt), (0x60, 0x70));
    let mut reader = gauge::Gauge::default();
    assert_eq!(reader.poll(&mut bus, 0).unwrap().percent, 69);
    assert_eq!(bus.bus.commands, [0x04, 0x500, 0x300, 0x1c, 0x500, 0x300]);
    assert_eq!(bus.bus.model.tar, 0x55);
    assert_eq!(bus.bus.model.enable_status, 0);
    bus.bus.model.attach(0x55, chip(None));
    assert_eq!(reader.poll(&mut bus, 5_000), None);
    assert_eq!(bus.bus.model.enable_status, 0);
    bus.bus.model.attach(0x55, chip(Some(0)));
    bus.bus.commands.clear();
    assert_eq!(reader.poll(&mut bus, 9_999), None);
    assert!(bus.bus.commands.is_empty());
    assert_eq!(reader.poll(&mut bus, 10_000).unwrap().percent, 0);
    assert_eq!(bus.bus.commands, [0x04, 0x500, 0x300, 0x1c, 0x500, 0x300]);
}

// ---- DW I2C tests --------------------------------------------------------------------------------------------------

#[test]
fn dw_i2c_start_checks_comp_type_and_programs_jr510_timings() {
    let mut m = DwModel::new();
    m.comp_type = 0;
    assert_eq!(DwI2c::start(m, 66_666_667, 400_000).err(), Some(Fault::Unclocked));

    let mut m = DwModel::new();
    m.comp_type = 0xDEAD_BEEF;
    assert_eq!(DwI2c::start(m, 66_666_667, 400_000).err(), Some(Fault::BadCompType(0xDEAD_BEEF)));

    let m = DwModel::new();
    assert_eq!(DwI2c::start(m, 66_666_667, 123_456).err(), Some(Fault::BadRate(66_666_667, 123_456)));

    let m = DwModel::new();
    let i2c = DwI2c::start(m, 66_666_667, 400_000).expect("fast mode start");
    assert_eq!(i2c.timing.speed, Speed::Fast400k);
    assert_eq!((i2c.timing.hcnt, i2c.timing.lcnt, i2c.timing.sda_hold), (43, 111, 21));
    assert_eq!(i2c.bus.con, 0x65);
    assert_eq!(i2c.bus.fs_hcnt, 43);
    assert_eq!(i2c.bus.fs_lcnt, 111);
    assert_eq!(i2c.bus.sda_hold, 21);

    // Standard 100 kHz timing calculation on 19.2 MHz.
    let std_t = compute_timing(19_200_000, 100_000).expect("std timing");
    assert_eq!(std_t.speed, Speed::Standard100k);
    assert!(std_t.hcnt >= 6 && std_t.lcnt >= 8);
    let m_std = DwModel::new();
    let i2c_std = DwI2c::start(m_std, 19_200_000, 100_000).expect("std mode start");
    assert_eq!(i2c_std.bus.ss_hcnt, std_t.hcnt as u32);
    assert_eq!(i2c_std.bus.ss_lcnt, std_t.lcnt as u32);
}

#[test]
fn dw_i2c_fault_paths_nack_arb_timeout_and_bad_addr() {
    let mut m = DwModel::new();
    let mut sc = Sc7a20Model::new();
    sc.nack_data = true;
    m.attach(SC7A20_ADDR, Box::new(sc));
    let mut i2c = DwI2c::start(m, 66_666_667, 400_000).unwrap();

    // Bad 7-bit address rejected before touching controller.
    assert_eq!(i2c.transfer(0x80, &[0x0F], &mut []), Err(Fault::BadAddress(0x80)));

    // Absent address -> AddressNack.
    let mut b = [0u8; 1];
    assert_eq!(i2c.read_regs(0x27, 0x01, &mut b), Err(Fault::AddressNack(ABRT_7B_ADDR_NOACK)));

    // Slave NACKing write data -> DataNack.
    assert_eq!(i2c.write_reg(SC7A20_ADDR, 0x20, 0x37), Err(Fault::DataNack(ABRT_TXDATA_NOACK)));

    // Arbitration lost.
    i2c.bus.inject_arb_lost = true;
    assert_eq!(i2c.read_reg(SC7A20_ADDR, 0x0F), Err(Fault::ArbitrationLost(ABRT_ARB_LOST)));
    i2c.bus.inject_arb_lost = false;

    // Stuck enable handshake.
    i2c.bus.stuck_enable = true;
    assert_eq!(i2c.read_reg(SC7A20_ADDR, 0x0F), Err(Fault::EnableTimeout(true)));
    i2c.bus.stuck_enable = false;

    // RX stall timeout.
    let mut m2 = DwModel::new();
    m2.attach(SC7A20_ADDR, Box::new(Sc7a20Model::new()));
    m2.stall_rx = true;
    let mut i2c2 = DwI2c::start(m2, 66_666_667, 400_000).unwrap();
    assert_eq!(i2c2.read_reg(SC7A20_ADDR, 0x0F), Err(Fault::Timeout));
}

// ---- SC7A20 & DA215S chip tests ------------------------------------------------------------------------------------

#[test]
fn sc7a20_detected_initialized_and_samples_decoded() {
    let mut sc = Sc7a20Model::new();
    sc.set_xyz_mg(-500, 1000, -250);
    let mut m = DwModel::new();
    m.attach(SC7A20_ADDR, Box::new(sc));
    let i2c = DwI2c::start(m, 66_666_667, 400_000).unwrap();

    let mut accel = Accel::probe_and_init(i2c, MountMatrix::IDENTITY).expect("SC7A20 detected");
    assert_eq!(accel.kind, ChipKind::Sc7a20);
    assert_eq!(accel.chip_id, SC7A20_WHO_AM_I);
    assert!(accel.i2c.bus.saw_restart);

    let s = accel.read_sample().expect("read sample");
    assert!((s.x_mg - (-500)).abs() <= 4, "x_mg={}", s.x_mg);
    assert!((s.y_mg - 1000).abs() <= 4, "y_mg={}", s.y_mg);
    assert!((s.z_mg - (-250)).abs() <= 4, "z_mg={}", s.z_mg);

    // Verify expected SC7A20 configuration registers were written.
    let mut m_check = DwModel::new();
    m_check.attach(SC7A20_ADDR, Box::new(Sc7a20Model::new()));
    let i2c_check = DwI2c::start(m_check, 66_666_667, 400_000).unwrap();
    let mut accel_check = Accel::probe_and_init(i2c_check, MountMatrix::IDENTITY).unwrap();
    assert_eq!(accel_check.i2c.read_reg(SC7A20_ADDR, SC7A20_REG_FIFO_CTRL).unwrap(), 0x00);
    assert_eq!(accel_check.i2c.read_reg(SC7A20_ADDR, SC7A20_REG_CTRL4).unwrap(), SC7A20_CTRL4_BDU_4G_HR);
    assert_eq!(accel_check.i2c.read_reg(SC7A20_ADDR, SC7A20_REG_CTRL1).unwrap(), SC7A20_CTRL1_25HZ_XYZ);
}

#[test]
fn da215s_fallback_detected_and_14bit_samples_decoded() {
    let mut da = Da215sModel::new();
    da.set_xyz_mg(980, -120, 45);
    let mut m = DwModel::new();
    m.attach(DA215S_ADDR, Box::new(da));
    let i2c = DwI2c::start(m, 66_666_667, 400_000).unwrap();

    let mut accel = Accel::probe_and_init(i2c, MountMatrix::IDENTITY).expect("DA215S fallback detected");
    assert_eq!(accel.kind, ChipKind::Da215s);
    assert_eq!(accel.chip_id, DA215S_CHIP_ID);
    assert_eq!(accel.i2c.read_reg(DA215S_ADDR, DA215S_REG_RES_RANGE).unwrap(), DA215S_RANGE_8G_14B);
    assert_eq!(accel.i2c.read_reg(DA215S_ADDR, DA215S_REG_ODR_AXIS).unwrap(), DA215S_ODR_31HZ_XYZ);
    assert_eq!(accel.i2c.read_reg(DA215S_ADDR, DA215S_REG_MODE_BW).unwrap(), DA215S_MODE_NORMAL);

    let s = accel.read_sample().expect("read DA215S sample");
    assert!((s.x_mg - 980).abs() <= 3, "x_mg={}", s.x_mg);
    assert!((s.y_mg - (-120)).abs() <= 3, "y_mg={}", s.y_mg);
    assert!((s.z_mg - 45).abs() <= 3, "z_mg={}", s.z_mg);
}

#[test]
fn no_accelerometer_returns_not_found() {
    let m = DwModel::new();
    let i2c = DwI2c::start(m, 66_666_667, 400_000).unwrap();
    assert_eq!(
        Accel::probe_and_init(i2c, MountMatrix::IDENTITY).err(),
        Some(AccelFault::NotFound { sc7a20_id: None, da215s_id: None })
    );

    // Wrong WHO_AM_I on 0x18 also fails cleanly.
    let mut bad_sc = Sc7a20Model::new();
    bad_sc.regs[SC7A20_REG_WHO_AM_I as usize] = 0x99;
    let mut m2 = DwModel::new();
    m2.attach(SC7A20_ADDR, Box::new(bad_sc));
    let i2c2 = DwI2c::start(m2, 66_666_667, 400_000).unwrap();
    assert_eq!(
        Accel::probe_and_init(i2c2, MountMatrix::IDENTITY).err(),
        Some(AccelFault::NotFound { sc7a20_id: Some(0x99), da215s_id: None })
    );
}

#[test]
fn mount_matrix_parsing_validation_and_transform() {
    // 90-degree Z rotation: x' = -y, y' = x, z' = z.
    let rot90 = MountMatrix::parse("0,-1,0,1,0,0,0,0,1").expect("valid mount matrix");
    let out = rot90.apply(Sample { x_mg: 100, y_mg: 1000, z_mg: -50 });
    assert_eq!(out, Sample { x_mg: -1000, y_mg: 100, z_mg: -50 });

    // Reject singular, non-unit, or wrong-length matrices.
    assert!(MountMatrix::parse("1,0,0,1,0,0,0,0,1").is_none());
    assert!(MountMatrix::parse("2,0,0,0,1,0,0,0,1").is_none());
    assert!(MountMatrix::parse("1,0,0,0,1,0").is_none());
}

// ---- Orientation classifier tests ----------------------------------------------------------------------------------

#[test]
fn classifier_transitions_hysteresis_flat_hold_and_debounce() {
    let mut c = Classifier::new(Orientation::Portrait0, false, Config::DEFAULT);

    // Two landscape samples are not enough (settle_samples = 3).
    let land90 = Sample { x_mg: 980, y_mg: 100, z_mg: 0 };
    assert_eq!(c.feed(land90), None);
    assert_eq!(c.feed(land90), None);
    assert_eq!(c.current(), Orientation::Portrait0);
    // Third sample commits Landscape90.
    assert_eq!(c.feed(land90), Some(Orientation::Landscape90));
    assert_eq!(c.current(), Orientation::Landscape90);

    // Diagonal 45°..50° samples stay inside hysteresis band -> no flip.
    let diag = Sample { x_mg: 660, y_mg: 750, z_mg: 0 };
    for _ in 0..5 {
        assert_eq!(c.feed(diag), None);
    }
    assert_eq!(c.current(), Orientation::Landscape90);

    // Flat on table (Z dominant) holds Landscape90.
    let flat = Sample { x_mg: 50, y_mg: 200, z_mg: 980 };
    for _ in 0..5 {
        assert_eq!(c.feed(flat), None);
    }
    assert_eq!(c.current(), Orientation::Landscape90);

    // Free-fall and shock are ignored.
    assert_eq!(c.feed(Sample { x_mg: 0, y_mg: 0, z_mg: 0 }), None);
    assert_eq!(c.feed(Sample { x_mg: 0, y_mg: 2400, z_mg: 0 }), None);
    assert_eq!(c.current(), Orientation::Landscape90);

    // Upside-down Portrait180 ignored when allow_portrait_180 is false.
    let port180 = Sample { x_mg: 0, y_mg: -1000, z_mg: 0 };
    for _ in 0..5 {
        assert_eq!(c.feed(port180), None);
    }
    assert_eq!(c.current(), Orientation::Landscape90);

    // Rotate to Landscape270 with a noise glitch interrupting debounce.
    let land270 = Sample { x_mg: -980, y_mg: 50, z_mg: 0 };
    assert_eq!(c.feed(land270), None);
    assert_eq!(c.feed(land270), None);
    assert_eq!(c.feed(land90), None); // glitch resets pending count
    assert_eq!(c.feed(land270), None);
    assert_eq!(c.feed(land270), None);
    assert_eq!(c.feed(land270), Some(Orientation::Landscape270));
    assert_eq!(c.current(), Orientation::Landscape270);

    // Back to Portrait0.
    let port0 = Sample { x_mg: 50, y_mg: 990, z_mg: 0 };
    assert_eq!(c.feed(port0), None);
    assert_eq!(c.feed(port0), None);
    assert_eq!(c.feed(port0), Some(Orientation::Portrait0));
}

#[test]
fn classifier_rotation_lock_manual_override_and_portrait_180() {
    let mut cfg = Config::DEFAULT;
    cfg.allow_portrait_180 = true;
    let mut c = Classifier::new(Orientation::Portrait0, false, cfg);

    // Enable rotation lock: gravity changes are ignored.
    c.set_locked(true);
    assert!(c.is_locked());
    let land90 = Sample { x_mg: 1000, y_mg: 0, z_mg: 0 };
    for _ in 0..5 {
        assert_eq!(c.feed(land90), None);
    }
    assert_eq!(c.current(), Orientation::Portrait0);

    // Manual override from Power-key menu works even while locked.
    assert!(c.set_manual(Orientation::Landscape90));
    assert!(!c.set_manual(Orientation::Landscape90));
    assert_eq!(c.current(), Orientation::Landscape90);

    // Unlocking resumes automatic rotation, including Portrait180 when enabled.
    c.set_locked(false);
    let port180 = Sample { x_mg: 0, y_mg: -1000, z_mg: 0 };
    assert_eq!(c.feed(port180), None);
    assert_eq!(c.feed(port180), None);
    assert_eq!(c.feed(port180), Some(Orientation::Portrait180));
    assert_eq!(c.current().degrees(), 180);
}

#[test]
fn args_parser_handles_defaults_overrides_and_clamps() {
    let d = args::parse("snps,designware-i2c");
    assert_eq!(d.compatible, "snps,designware-i2c");
    assert_eq!(d.clock_hz, None);
    assert_eq!(d.bus_hz, 400_000);
    assert_eq!(d.poll_ms, 100);
    assert_eq!(d.mount, MountMatrix::IDENTITY);
    assert!(!d.locked);
    assert!(!d.allow_180);

    let a = args::parse(
        "snps,designware-i2c clock=66666667 bus-hz=100000 poll-ms=5 settle=99 mount=0,1,0,-1,0,0,0,0,1 lock=on allow180=true",
    );
    assert_eq!(a.clock_hz, Some(66_666_667));
    assert_eq!(a.bus_hz, 100_000);
    assert_eq!(a.poll_ms, 20); // clamped to minimum 20 ms
    assert_eq!(a.settle, 20); // clamped to maximum 20
    assert_eq!(a.mount, MountMatrix { m: [[0, 1, 0], [-1, 0, 0], [0, 0, 1]] });
    assert!(a.locked);
    assert!(a.allow_180);
}

#[test]
fn sc7a20_poco_face_up_bursts_hold_the_previous_rotation() {
    // 20261214T231603Z-accel-samples: startup followed by three settled +Z readings.
    let bursts = [
        ([0x00, 0x00, 0x70, 0x00, 0xc0, 0x0b], [0, 13, 367]),
        ([0xe0, 0xff, 0x70, 0x01, 0xf0, 0x1f], [-3, 44, 998]),
        ([0xb0, 0xff, 0x60, 0x01, 0x70, 0x1f], [-9, 42, 982]),
        ([0xe0, 0xff, 0x50, 0x01, 0x40, 0x1f], [-3, 41, 976]),
    ];
    for initial in [Orientation::Portrait0, Orientation::Landscape90, Orientation::Landscape270] {
        let mut c = Classifier::new(initial, false, Config::DEFAULT);
        for (bytes, mg) in bursts {
            let s = chip::decode_sc7a20_4g(&bytes);
            assert_eq!([s.x_mg, s.y_mg, s.z_mg], mg);
            assert_eq!(c.feed(s), None);
            assert_eq!(c.current(), initial);
        }
    }
}

#[test]
fn i2c_errors_break_the_settling_sequence() {
    let mut c = Classifier::new(Orientation::Portrait0, false, Config::DEFAULT);
    let landscape = Sample { x_mg: 990, y_mg: 0, z_mg: 0 };
    for _ in 0..2 {
        assert_eq!(c.feed(landscape), None);
    }
    c.missed_sample();
    for _ in 0..2 {
        assert_eq!(c.feed(landscape), None);
        assert_eq!(c.current(), Orientation::Portrait0);
    }
    assert_eq!(c.feed(landscape), Some(Orientation::Landscape90));
    c.set_locked(true);
    c.missed_sample();
    assert!(c.is_locked());
    assert_eq!(c.current(), Orientation::Landscape90);
}

#[test]
fn disable_timeout_rejects_even_a_completed_read() {
    let mut m = DwModel::new();
    m.attach(SC7A20_ADDR, Box::new(Sc7a20Model::new()));
    let mut i2c = DwI2c::start(m, 66_666_667, 400_000).unwrap();
    i2c.bus.stuck_disable = true;
    assert_eq!(i2c.read_reg(SC7A20_ADDR, SC7A20_REG_WHO_AM_I), Err(Fault::EnableTimeout(false)));
    i2c.bus.stuck_disable = false;
    assert_eq!(i2c.read_reg(SC7A20_ADDR, SC7A20_REG_WHO_AM_I), Ok(SC7A20_WHO_AM_I));
}

#[test]
fn frost_sc7a20_measured_mount_respects_orientation_and_explicit_override() {
    let a = args::parse("snps,designware-i2c");
    let mount = a.mount_for(chip::ChipKind::Sc7a20);
    assert!(mount.is_valid());
    assert_eq!(a.mount_for(chip::ChipKind::Da215s), MountMatrix::IDENTITY);
    let explicit = args::parse("snps,designware-i2c mount=1,0,0,0,1,0,0,0,1");
    assert_eq!(explicit.mount_for(chip::ChipKind::Sc7a20), MountMatrix::IDENTITY);
    let mut c = Classifier::new(Orientation::Landscape270, false, Config::DEFAULT);
    for (target, bursts) in [
        (Orientation::Portrait0, [
            [0x00, 0xfd, 0x60, 0xe9, 0xd0, 0x15],
            [0xd0, 0xfc, 0x50, 0xe9, 0x20, 0x16],
            [0x90, 0xfb, 0x20, 0xe9, 0x50, 0x15],
            [0xa0, 0xfd, 0x20, 0xe8, 0x00, 0x14],
        ]),
        (Orientation::Landscape90, [
            [0xc0, 0xdf, 0xb0, 0x00, 0xe0, 0x00],
            [0xc0, 0xdf, 0xc0, 0x00, 0x40, 0x00],
            [0xa0, 0xdf, 0x40, 0x01, 0x70, 0x00],
            [0xd0, 0xdf, 0xf0, 0x00, 0x50, 0x00],
        ]),
    ] {
        for (i, bytes) in bursts.iter().enumerate() {
            let sample = mount.apply(chip::decode_sc7a20_4g(bytes));
            assert_eq!(c.feed(sample), (i == 2).then_some(target));
        }
        assert_eq!(c.current(), target);
    }
}

#[test]
fn display_reports_only_settled_samples_and_retries_with_a_bounded_rate() {
    let mut classifier = Classifier::new(Orientation::Portrait0, false, Config::DEFAULT);
    let mut tx = orient::Reports::default();
    let upright = Sample { x_mg: 2, y_mg: 993, z_mg: 34 };
    let right = Sample { x_mg: 986, y_mg: 15, z_mg: 43 };
    let flat = Sample { x_mg: 8, y_mg: 18, z_mg: 970 };
    for now in [100, 200] { assert_eq!(tx.next(&mut classifier, upright, now), None); }
    assert_eq!(tx.next(&mut classifier, upright, 300), Some(Orientation::Portrait0));
    tx.sent(Orientation::Portrait0, 300, false);
    assert_eq!(tx.next(&mut classifier, upright, 799), None);
    assert_eq!(tx.next(&mut classifier, upright, 800), Some(Orientation::Portrait0));
    tx.sent(Orientation::Portrait0, 800, true);
    assert_eq!(tx.next(&mut classifier, upright, 2799), None);
    assert_eq!(tx.next(&mut classifier, upright, 2800), Some(Orientation::Portrait0));
    tx.sent(Orientation::Portrait0, 2800, true);
    for now in [2900, 3000] { assert_eq!(tx.next(&mut classifier, right, now), None); }
    classifier.missed_sample();
    for now in [3200, 3300] { assert_eq!(tx.next(&mut classifier, right, now), None); }
    assert_eq!(tx.next(&mut classifier, right, 3400), Some(Orientation::Landscape90));
    tx.sent(Orientation::Landscape90, 3400, false);
    assert_eq!(tx.next(&mut classifier, flat, 4000), None);
    assert_eq!(tx.next(&mut classifier, right, 4100), None);
    classifier.set_locked(true);
    for now in [4200, 4300, 4400] { assert_eq!(tx.next(&mut classifier, right, now), None); }
}

#[test]
fn fresh_gravity_in_native_coordinates_and_idle_rate_restored() {
    let mut bus = DwModel::new();
    bus.attach(SC7A20_ADDR, Box::new(Sc7a20Model::new()));
    let i2c = DwI2c::start(bus, 66_666_667, 400_000).unwrap();
    let mut sensor = Accel::probe_and_init(i2c, MountMatrix::IDENTITY).unwrap();
    for (active, expected) in [(true, 0x47), (false, 0x37)] {
        sensor.streaming(active).unwrap();
        assert_eq!(sensor.i2c.read_reg(SC7A20_ADDR, SC7A20_REG_CTRL1).unwrap(), expected);
    }
    for (status, ready) in [(0, false), (0x07, false), (0x08, true), (0x88, true)] {
        sensor.i2c.write_reg(SC7A20_ADDR, chip::SC7A20_REG_STATUS, status).unwrap();
        assert_eq!(sensor.fresh().unwrap(), ready);
    }
    let panel = chip::Sample { x_mg: -999, y_mg: 999, z_mg: -1 };
    assert_eq!(orient::axes(panel).map(|v| v as i16), [-999, 999, -1]);
}
