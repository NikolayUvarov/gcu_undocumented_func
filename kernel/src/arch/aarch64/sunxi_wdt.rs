// The Allwinner A31's watchdog registers (100004-PRT-0015), which the A64, the H5 and the H616 have, as the SoCs' user
// manuals name them; kept apart from the hardware, so tests/sunxi_watchdog_host.rs runs this against a model of them.
pub const CTRL: usize = 0x10;
pub const CFG: usize = 0x14;
pub const MODE: usize = 0x18;
pub const RESTART: u32 = 0xA57 << 1 | 1; // CTRL: the key and the restart bit
pub const SYSTEM: u32 = 0b01; // CFG bits 1:0: an expiry resets the whole system
pub const ENABLE: u32 = 1; // MODE bit 0
pub const SIXTEEN: u32 = 0xB << 4; // MODE bits 7:4: the interval, 16 s
pub const HALF: u32 = 0; // MODE bits 7:4: the shortest interval, 0.5 s (100004-PRT-0020)
pub const SECONDS: u32 = 16;

#[derive(Clone, Copy)]
pub struct Layout { pub ctrl: usize, pub cfg: usize, pub mode: usize, pub key: u32 }
pub const A31: Layout = Layout { ctrl: CTRL, cfg: CFG, mode: MODE, key: 0 };
// Vendor sunxi_wdt.c wdt_v103_reg: shifted registers and a key on every CFG/MODE write.
pub const V103: Layout = Layout { ctrl: 0x0C, cfg: 0x10, mode: 0x14, key: 0x16AA_0000 };

/// The watchdog's 32-bit registers, by their offset from its base.
pub trait Registers {
    fn layout(&self) -> Layout { A31 }
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
}

/// Sets it to reset the whole system 16 s after the last restart and starts it; else why not, and it is left stopped.
pub fn arm(r: &mut impl Registers) -> Result<(), &'static str> { arm_at(r, SIXTEEN) }

/// The same with `interval` (MODE bits 7:4): HALF before a reboot, so a firmware reset that does not come back is followed by its own.
pub fn arm_at(r: &mut impl Registers, interval: u32) -> Result<(), &'static str> {
    let l = r.layout();
    r.write(l.mode, interval | l.key);
    r.write(l.ctrl, RESTART);
    let config = (r.read(l.cfg) & !0b11 | SYSTEM) | l.key;
    r.write(l.cfg, config);
    r.write(l.mode, interval | ENABLE | l.key);
    if r.read(l.cfg) & 0b11 != SYSTEM || r.read(l.mode) & 0xF1 != interval | ENABLE {
        r.write(l.mode, l.key);
        return Err("ITS REGISTERS DO NOT TAKE THE SETTING");
    }
    r.write(l.ctrl, RESTART);
    Ok(())
}

/// The count started again.
pub fn restart(r: &mut impl Registers) { let l = r.layout(); r.write(l.ctrl, RESTART); }

/// The watchdog stopped.
pub fn disable(r: &mut impl Registers) { let l = r.layout(); r.write(l.mode, l.key); }
