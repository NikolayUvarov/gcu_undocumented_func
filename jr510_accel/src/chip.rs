//! Accelerometer drivers for the POCO C40 (100005-MOB-0046): Silan SC7A20 at 0x18 (confirmed fitted on the bench
//! phone in run 20261213T181952Z-accel-probe, WHO_AM_I = 0x11) and MiraMEMS DA215S second source at 0x27 (CHIP_ID =
//! 0x13). Converts raw 12-bit/14-bit samples to milli-g and applies a 3x3 integer board mount matrix.
//! No `mind` dependency: tested in tests/jr510_accel_host.rs.
#![allow(dead_code)]

use crate::dw_i2c::I2cBus;

/// Silan SC7A20 (LIS3DH-compatible) constants (sshub.bin VA 0x3303d1bc..0x3303e682).
pub const SC7A20_ADDR: u8 = 0x18;
pub const SC7A20_REG_WHO_AM_I: u8 = 0x0F;
pub const SC7A20_WHO_AM_I: u8 = 0x11;
pub const SC7A20_REG_CTRL1: u8 = 0x20;
pub const SC7A20_REG_CTRL3: u8 = 0x22;
pub const SC7A20_REG_CTRL4: u8 = 0x23;
pub const SC7A20_REG_CTRL5: u8 = 0x24;
pub const SC7A20_REG_STATUS: u8 = 0x27;
pub const SC7A20_REG_OUT_X_L: u8 = 0x28;
pub const SC7A20_REG_FIFO_CTRL: u8 = 0x2E;
/// Auto-increment bit for multi-byte register reads on SC7A20/LIS3DH.
pub const SC7A20_AUTO_INC: u8 = 0x80;
/// CTRL1: 25 Hz ODR (0x30), normal mode, Z/Y/X enabled (0x07).
pub const SC7A20_CTRL1_25HZ_XYZ: u8 = 0x37;
pub const SC7A20_CTRL1_50HZ_XYZ: u8 = 0x47;
/// CTRL4: BDU=1 (0x80), FS=±4g (0x10), HR=1 (0x08) -> 12-bit left-justified, 2 mg/LSB (matches sshub.bin 0x98).
pub const SC7A20_CTRL4_BDU_4G_HR: u8 = 0x98;

/// MiraMEMS DA215S second-source constants (sshub.bin VA 0x3303fb4c..0x3303fc38).
pub const DA215S_ADDR: u8 = 0x27;
pub const DA215S_REG_SPI_CFG: u8 = 0x00;
pub const DA215S_REG_CHIP_ID: u8 = 0x01;
pub const DA215S_CHIP_ID: u8 = 0x13;
pub const DA215S_REG_ACC_X_L: u8 = 0x02;
pub const DA215S_REG_RES_RANGE: u8 = 0x0F;
pub const DA215S_REG_ODR_AXIS: u8 = 0x10;
pub const DA215S_REG_MODE_BW: u8 = 0x11;
/// Soft reset command (sets soft-reset bits in reg 0x00).
pub const DA215S_SOFT_RESET: u8 = 0x24;
/// ±8g, 14-bit resolution (matches sshub.bin 0x42): 1024 LSB/g.
pub const DA215S_RANGE_8G_14B: u8 = 0x42;
/// 31.25 Hz ODR, all 3 axes enabled.
pub const DA215S_ODR_31HZ_XYZ: u8 = 0x05;
/// Normal active power mode.
pub const DA215S_MODE_NORMAL: u8 = 0x1E;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipKind {
    Sc7a20,
    Da215s,
}

impl ChipKind {
    pub fn name(self) -> &'static str {
        match self {
            ChipKind::Sc7a20 => "SC7A20",
            ChipKind::Da215s => "DA215S",
        }
    }

    pub fn address(self) -> u8 {
        match self {
            ChipKind::Sc7a20 => SC7A20_ADDR,
            ChipKind::Da215s => DA215S_ADDR,
        }
    }
}

/// 3-axis acceleration sample in milli-g (1000 mg = 1 g).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Sample {
    pub x_mg: i32,
    pub y_mg: i32,
    pub z_mg: i32,
}

/// Orthogonal 3x3 integer board mount matrix (entries in {-1, 0, 1}, det = ±1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MountMatrix {
    pub m: [[i8; 3]; 3],
}

impl MountMatrix {
    pub const IDENTITY: MountMatrix = MountMatrix {
        m: [[1, 0, 0], [0, 1, 0], [0, 0, 1]],
    };

    /// Validates that each row/col has one ±1 and determinant is ±1.
    pub fn is_valid(&self) -> bool {
        for r in 0..3 {
            let mut nz = 0;
            for c in 0..3 {
                let v = self.m[r][c];
                if v != -1 && v != 0 && v != 1 {
                    return false;
                }
                if v != 0 {
                    nz += 1;
                }
            }
            if nz != 1 {
                return false;
            }
        }
        let m = &self.m;
        let det = (m[0][0] as i32) * ((m[1][1] as i32) * (m[2][2] as i32) - (m[1][2] as i32) * (m[2][1] as i32))
            - (m[0][1] as i32) * ((m[1][0] as i32) * (m[2][2] as i32) - (m[1][2] as i32) * (m[2][0] as i32))
            + (m[0][2] as i32) * ((m[1][0] as i32) * (m[2][1] as i32) - (m[1][1] as i32) * (m[2][0] as i32));
        det == 1 || det == -1
    }

    pub fn apply(&self, raw: Sample) -> Sample {
        let v = [raw.x_mg, raw.y_mg, raw.z_mg];
        let dot = |row: [i8; 3]| -> i32 {
            (row[0] as i32) * v[0] + (row[1] as i32) * v[1] + (row[2] as i32) * v[2]
        };
        Sample { x_mg: dot(self.m[0]), y_mg: dot(self.m[1]), z_mg: dot(self.m[2]) }
    }

    /// Parses 9 comma-separated integers (`1,0,0,0,1,0,0,0,1`).
    pub fn parse(s: &str) -> Option<Self> {
        let mut vals = [0i8; 9];
        let mut count = 0usize;
        for part in s.split(',') {
            if count >= 9 {
                return None;
            }
            vals[count] = match part.trim() {
                "-1" => -1,
                "0" => 0,
                "1" => 1,
                _ => return None,
            };
            count += 1;
        }
        if count != 9 {
            return None;
        }
        let mat = MountMatrix {
            m: [
                [vals[0], vals[1], vals[2]],
                [vals[3], vals[4], vals[5]],
                [vals[6], vals[7], vals[8]],
            ],
        };
        if mat.is_valid() { Some(mat) } else { None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccelFault<F> {
    Bus(F),
    /// Neither SC7A20 (0x18 -> 0x11) nor DA215S (0x27 -> 0x13) answered with its ID.
    NotFound { sc7a20_id: Option<u8>, da215s_id: Option<u8> },
}

/// Decodes SC7A20 6-byte raw output (12-bit left-justified little-endian, ±4g -> 512 LSB/g) into milli-g.
pub fn decode_sc7a20_4g(buf: &[u8; 6]) -> Sample {
    let raw = |lo: u8, hi: u8| -> i32 { (i16::from_le_bytes([lo, hi]) >> 4) as i32 };
    let to_mg = |counts: i32| -> i32 { (counts * 1000) / 512 };
    Sample {
        x_mg: to_mg(raw(buf[0], buf[1])),
        y_mg: to_mg(raw(buf[2], buf[3])),
        z_mg: to_mg(raw(buf[4], buf[5])),
    }
}

/// Decodes DA215S 6-byte raw output (14-bit left-justified little-endian, ±8g -> 1024 LSB/g) into milli-g.
pub fn decode_da215s_8g(buf: &[u8; 6]) -> Sample {
    let raw = |lo: u8, hi: u8| -> i32 { (i16::from_le_bytes([lo, hi]) >> 2) as i32 };
    let to_mg = |counts: i32| -> i32 { (counts * 1000) / 1024 };
    Sample {
        x_mg: to_mg(raw(buf[0], buf[1])),
        y_mg: to_mg(raw(buf[2], buf[3])),
        z_mg: to_mg(raw(buf[4], buf[5])),
    }
}

pub struct Accel<I: I2cBus> {
    pub i2c: I,
    pub kind: ChipKind,
    pub chip_id: u8,
    pub mount: MountMatrix,
}

impl<I: I2cBus> Accel<I> {
    /// Probes SC7A20 (0x18) first, then DA215S (0x27), and initializes the detected chip for polled readout.
    pub fn probe_and_init(mut i2c: I, mount: MountMatrix) -> Result<Self, AccelFault<I::Fault>> {
        let sc_id = i2c.read_reg(SC7A20_ADDR, SC7A20_REG_WHO_AM_I).ok();
        if sc_id == Some(SC7A20_WHO_AM_I) {
            i2c.write_reg(SC7A20_ADDR, SC7A20_REG_FIFO_CTRL, 0x00).map_err(AccelFault::Bus)?;
            i2c.write_reg(SC7A20_ADDR, SC7A20_REG_CTRL3, 0x00).map_err(AccelFault::Bus)?;
            i2c.write_reg(SC7A20_ADDR, SC7A20_REG_CTRL5, 0x00).map_err(AccelFault::Bus)?;
            i2c.write_reg(SC7A20_ADDR, SC7A20_REG_CTRL4, SC7A20_CTRL4_BDU_4G_HR).map_err(AccelFault::Bus)?;
            i2c.write_reg(SC7A20_ADDR, SC7A20_REG_CTRL1, SC7A20_CTRL1_25HZ_XYZ).map_err(AccelFault::Bus)?;
            return Ok(Accel { i2c, kind: ChipKind::Sc7a20, chip_id: SC7A20_WHO_AM_I, mount });
        }

        let da_id = i2c.read_reg(DA215S_ADDR, DA215S_REG_CHIP_ID).ok();
        if da_id == Some(DA215S_CHIP_ID) {
            i2c.write_reg(DA215S_ADDR, DA215S_REG_SPI_CFG, DA215S_SOFT_RESET).map_err(AccelFault::Bus)?;
            i2c.write_reg(DA215S_ADDR, DA215S_REG_RES_RANGE, DA215S_RANGE_8G_14B).map_err(AccelFault::Bus)?;
            i2c.write_reg(DA215S_ADDR, DA215S_REG_ODR_AXIS, DA215S_ODR_31HZ_XYZ).map_err(AccelFault::Bus)?;
            i2c.write_reg(DA215S_ADDR, DA215S_REG_MODE_BW, DA215S_MODE_NORMAL).map_err(AccelFault::Bus)?;
            return Ok(Accel { i2c, kind: ChipKind::Da215s, chip_id: DA215S_CHIP_ID, mount });
        }

        Err(AccelFault::NotFound { sc7a20_id: sc_id, da215s_id: da_id })
    }

    /// Raise the SC7A20 data rate only for an active tilt reader.
    pub fn streaming(&mut self, on: bool) -> Result<(), I::Fault> {
        let rate = if on { SC7A20_CTRL1_50HZ_XYZ } else { SC7A20_CTRL1_25HZ_XYZ };
        self.i2c.write_reg(SC7A20_ADDR, SC7A20_REG_CTRL1, rate)
    }

    /// ZYXDA marks a new XYZ sample. Do not renew the age with a duplicate.
    pub fn fresh(&mut self) -> Result<bool, I::Fault> {
        self.i2c.read_reg(SC7A20_ADDR, SC7A20_REG_STATUS).map(|status| status & 8 != 0)
    }

    /// Reads one raw 3-axis sample in milli-g (before board mount transform).
    pub fn read_raw(&mut self) -> Result<Sample, AccelFault<I::Fault>> {
        let mut buf = [0u8; 6];
        match self.kind {
            ChipKind::Sc7a20 => {
                self.i2c
                    .read_regs(SC7A20_ADDR, SC7A20_REG_OUT_X_L | SC7A20_AUTO_INC, &mut buf)
                    .map_err(AccelFault::Bus)?;
                Ok(decode_sc7a20_4g(&buf))
            }
            ChipKind::Da215s => {
                self.i2c
                    .read_regs(DA215S_ADDR, DA215S_REG_ACC_X_L, &mut buf)
                    .map_err(AccelFault::Bus)?;
                Ok(decode_da215s_8g(&buf))
            }
        }
    }

    /// Reads one 3-axis sample in milli-g in the phone's body frame.
    pub fn read_sample(&mut self) -> Result<Sample, AccelFault<I::Fault>> {
        let raw = self.read_raw()?;
        Ok(self.mount.apply(raw))
    }
}
