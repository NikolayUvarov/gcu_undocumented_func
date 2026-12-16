//! The PM6125 on frost has separate actions for dropping PS_HOLD and holding Power (100005-MOB-0072).
use crate::{
    jr510_pmic,
    serve::Error,
    spmi::{Arbiter, Bus},
};

const TYPE: u16 = 0x804;
const SUBTYPE: u16 = 0x805;
const STATUS: u16 = 0x810;
const PS_HOLD: u16 = 0x85a;
const TRIGGER_EN: u16 = 0x880;
const KEY_WAKE: u8 = 1 << 7;
const CABLE_WAKE: u8 = (1 << 6) | (1 << 4);
const POWER: u16 = 0x842;
const ENABLE: u8 = 0x80;
const MASK: u8 = 0x0f;
const SHUTDOWN: u8 = 4;

pub trait Port {
    fn read(&mut self, address: u16) -> Result<u8, Error>;
    fn write(&mut self, address: u16, value: u8) -> Result<(), Error>;
    fn wait(&mut self, milliseconds: usize);
}

pub struct Pmic<'a, B: Bus>(pub &'a mut Arbiter<B>, pub fn(usize));
impl<B: Bus> Port for Pmic<'_, B> {
    fn read(&mut self, address: u16) -> Result<u8, Error> {
        Ok(self.0.read(0, address)?)
    }
    fn write(&mut self, address: u16, value: u8) -> Result<(), Error> {
        Ok(self.0.write(0, address, value)?)
    }
    fn wait(&mut self, milliseconds: usize) {
        (self.1)(milliseconds);
    }
}

fn check(p: &mut impl Port) -> Result<(), Error> {
    if p.read(TYPE)? != 1 || p.read(SUBTYPE)? != 4 {
        return Err(Error::Failed);
    }
    Ok(())
}

fn verified(p: &mut impl Port, addr: u16, value: u8) -> Result<(), Error> {
    p.write(addr, value)?;
    if p.read(addr)? != value {
        return Err(Error::Failed);
    }
    Ok(())
}

// A failed write can still have reached the device. Always try to put the original enable byte back.
fn shutdown(p: &mut impl Port, at: u16) -> Result<(), Error> {
    let old = p.read(at)?;
    let control = p.read(at + 1)?;
    if control & ENABLE == 0 || !matches!(old & MASK, 1 | SHUTDOWN | 7 | 8) {
        return Err(Error::Failed);
    }
    let value = (old & !MASK) | SHUTDOWN;
    if value == old {
        return Ok(());
    }
    let off = control & !ENABLE;
    let result = (|| {
        verified(p, at + 1, off)?;
        p.wait(1);
        verified(p, at, value)?;
        verified(p, at + 1, control)?;
        if p.read(at)? != value {
            return Err(Error::Failed);
        }
        Ok(())
    })();
    if result.is_err() {
        if verified(p, at + 1, off).is_ok() {
            p.wait(1);
            let _ = verified(p, at, old);
        }
        if verified(p, at + 1, control).is_err() {
            let _ = verified(p, at + 1, control);
        }
    }
    result
}

// Gen2 PON controls wake sources separately from the charger. Preserve the physical Power key.
fn shutdown_without_cable_wake(p: &mut impl Port, at: u16) -> Result<(), Error> {
    let old = p.read(TRIGGER_EN)?;
    if old & KEY_WAKE == 0 {
        return Err(Error::Failed);
    }
    let value = old & !CABLE_WAKE;
    if value == old {
        return shutdown(p, at);
    }
    let result = verified(p, TRIGGER_EN, value).and_then(|()| shutdown(p, at));
    if result.is_err() && verified(p, TRIGGER_EN, old).is_err() {
        let _ = verified(p, TRIGGER_EN, old);
    }
    result
}

// The second-stage key action is independent of PS_HOLD. Leave timing, RESIN and combination controls alone.
pub fn long_power(p: &mut impl Port) -> Result<(), Error> {
    check(p)?;
    // Require the observed independent Power + Volume Down warm reset before changing Power alone.
    if p.read(STATUS)? & 3 != 0 || p.read(0x84a)? & MASK != 1 || p.read(0x84b)? & ENABLE == 0 {
        return Err(Error::Failed);
    }
    shutdown_without_cable_wake(p, POWER)
}

pub fn prepare(p: &mut impl Port, badge: u16, sender: u64) -> Result<(), Error> {
    if badge != jr510_pmic::BADGE_OFF || sender != 1 {
        return Err(Error::Denied);
    }
    check(p)?;
    // The confirm event arrives before release. Require two consecutive released samples.
    let mut up = false;
    for _ in 0..121 {
        let released = p.read(STATUS)? & 3 == 0;
        if up && released {
            return shutdown_without_cable_wake(p, PS_HOLD);
        }
        up = released;
        p.wait(20);
    }
    Err(Error::Timeout)
}
