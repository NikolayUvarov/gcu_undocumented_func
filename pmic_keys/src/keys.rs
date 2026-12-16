//! The phone's three keys as the PMIC shows them, and what each does: the PON block's real-time status (power and RESIN,
//! which frost wires to volume down) and a PMIC GPIO for volume up, active low (Xiaomi's frost tree: jlq_jr510.dts,
//! `gpio_keys`, `pm6125_gpios 5`). Two equal samples, a poll apart, make a change; a held volume key repeats as a
//! keyboard's does. A short Power press and a hold issue different events, once per press. No `mind` here: tests/pmic_keys_host.rs.
#![allow(dead_code)]

/// The PON block's interrupt real-time status (base + 0x10): KPDPWR_N in bit 0, RESIN_N in bit 1 (Linux's
/// qpnp-power-on.c, U-Boot's button-qcom-pmic.c).
pub const PON_RT_STS: u16 = 0x10;
pub const PON_POWER: u8 = 1 << 0;
pub const PON_RESIN: u8 = 1 << 1;
/// A PMIC GPIO's block (Linux's pinctrl-spmi-gpio.c): GPIO n at 0xC000 + (n - 1) * 0x100.
pub const GPIO_BASE: u16 = 0xC000;
pub const GPIO_TYPE: u16 = 0x04;
pub const GPIO_SUBTYPE: u16 = 0x05;
pub const GPIO_RT_STS: u16 = 0x10;
pub const GPIO_MODE_CTL: u16 = 0x40;
pub const GPIO_DIG_PULL_CTL: u16 = 0x42;
pub const GPIO_EN_CTL: u16 = 0x46;
pub const GPIO_TYPE_VALUE: u8 = 0x10;
/// PON's type register reads 1 (the QPNP PON peripheral).
pub const PON_TYPE: u16 = 0x04;
pub const PON_TYPE_VALUE: u8 = 0x01;

/// A PMIC GPIO's block address.
pub const fn gpio(n: u8) -> u16 { GPIO_BASE + (n as u16 - 1) * 0x100 }

/// Whether a GPIO's configuration reads it: a digital input (MODE_CTL's direction 0, or 2: input and output; LV/MV
/// blocks keep it in bits 1:0, older ones in 6:4) whose block is enabled (EN_CTL bit 7).
pub fn gpio_reads(subtype: u8, mode: u8, enable: u8) -> bool {
    let lv_mv = subtype == 0x10 || subtype == 0x11;
    let direction = if lv_mv { mode & 0x3 } else { (mode >> 4) & 0x7 };
    (direction == 0 || direction == 2) && enable & 0x80 != 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key { Power, VolumeDown, VolumeUp }
pub const KEYS: [Key; 3] = [Key::Power, Key::VolumeDown, Key::VolumeUp];

/// What the keys read in one poll; None for a key not read (its register failed, or the GPIO is not an input).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sample { pub power: Option<bool>, pub down: Option<bool>, pub up: Option<bool> }

impl Sample {
    /// The PON status and the GPIO's (None where not read); volume up is pressed when its line is low.
    pub fn from(pon: Option<u8>, up_line: Option<u8>) -> Self {
        Sample {
            power: pon.map(|s| s & PON_POWER != 0),
            down: pon.map(|s| s & PON_RESIN != 0),
            up: up_line.map(|s| s & 1 == 0),
        }
    }
    fn of(&self, key: Key) -> Option<bool> { match key { Key::Power => self.power, Key::VolumeDown => self.down, Key::VolumeUp => self.up } }
}

/// What a poll sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    /// A volume key's press (true, and each repeat) or release (false).
    Volume(Key, bool),
    /// Power pressed and released before LONG_MS.
    PowerTap,
    /// Power held LONG_MS (said once a press).
    PowerHeld,
    /// Power pressed (said, nothing sent).
    PowerDown,
}

pub const LONG_MS: u64 = 2_000;
pub const REPEAT_DELAY_MS: u64 = 500;
pub const REPEAT_EVERY_MS: u64 = 150;

#[derive(Clone, Copy, Default)]
struct State { stable: bool, edge: Option<u64>, first_down: u64, pressed_at: u64, next_repeat: u64, long_said: bool }

/// The keys' debounced states, and when each was pressed.
pub struct Keys { state: [State; 3] }

impl Default for Keys { fn default() -> Self { Self::new() } }

impl Keys {
    pub fn new() -> Self { Keys { state: [State::default(); 3] } }

    /// Whether `key` is held as debounced.
    pub fn held(&self, key: Key) -> bool { self.state[key as usize].stable }

    /// One poll at `now` (ms); `out` gets what it sends.
    pub fn poll(&mut self, sample: Sample, now: u64, confirming: bool, out: &mut impl FnMut(Out)) {
        for key in KEYS {
            let state = &mut self.state[key as usize];
            let Some(level) = sample.of(key) else { state.edge = None; continue };
            if level != state.stable {
                // A change counts once two polls in a row read it.
                let Some(edge) = state.edge.take() else { state.edge = Some(now); continue };
                state.stable = level;
                if level {
                    state.first_down = edge;
                    state.pressed_at = now;
                    state.next_repeat = now + REPEAT_DELAY_MS;
                    state.long_said = false;
                }
                match (key, level) {
                    (Key::Power, true) => out(Out::PowerDown),
                    // Release can coincide with the threshold. Compare first samples so late debounce cannot lengthen a tap.
                    (Key::Power, false) => if !state.long_said {
                        out(if edge.saturating_sub(state.first_down) >= LONG_MS { Out::PowerHeld } else { Out::PowerTap });
                    },
                    (_, pressed) => out(Out::Volume(key, pressed)),
                }
                continue;
            }
            state.edge = None;
            if !level { continue; }
            match key {
                // Confirm only on debounced release so a held key cannot outlast the PMIC release deadline.
                Key::Power => if !confirming && !state.long_said && now.saturating_sub(state.pressed_at) >= LONG_MS { state.long_said = true; out(Out::PowerHeld) },
                _ => if now >= state.next_repeat { state.next_repeat = now + REPEAT_EVERY_MS; out(Out::Volume(key, true)) },
            }
        }
    }
}
