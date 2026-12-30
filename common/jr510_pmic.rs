// What each client of spmi_pmic may touch in the POCO C40's PM6125, by its badge (100005-KRN-0361, 100005-MOB-0030).
// init mints each client with one of these badges; the service refuses by the badge alone, never by what a request says.
// No `mind` here: init, spmi_pmic and tests/spmi_pmic_host.rs include it.
#![allow(dead_code)]

/// Registers `base..base + length` of `slave`; `writes` lists the values that may be written there (none: read only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grant { pub slave: u8, pub base: u16, pub length: u16, pub writes: &'static [u8] }

impl Grant {
    pub fn holds(&self, slave: u8, address: u16) -> bool {
        slave == self.slave && address >= self.base && (address - self.base) < self.length
    }
}

/// pmic_keys (100005-DRV-0144): the PON block (power; RESIN, volume down) and PMIC GPIO 5 (volume up), read only.
pub const BADGE_KEYS: u16 = 1;
/// init: the reboot reason, written before init restarts the phone, so that its bootloader opens fastboot.
pub const BADGE_REBOOT_REASON: u16 = 2;
/// Only init can ask to prepare shutdown. This badge grants no raw register reads or writes.
pub const BADGE_OFF: u16 = 3;
pub const CRITICAL_PERCENT: u8 = 3;
// The full byte also exposes Power and Volume Down. Only bit 2 determines supply.
pub const BADGE_SUPPLY: u16 = 4;
pub const PON_RT: u16 = 0x0810;
pub fn cable(value: u8) -> Option<bool> { (value != 0xff).then_some(value & 4 != 0) }
const SUPPLY: [Grant; 1] = [Grant { slave: 0, base: PON_RT, length: 1, writes: &[] }];
pub const SHELL_OFF: &str = "frost-pm6125";
pub fn off_allowed(badge: u16, caller: u64, shell: u64, mode: u16) -> bool {
    badge == mode && shell != 0 && caller == shell
}

/// The PON block of slave 0 (Xiaomi's frost tree: `qcom,power-on@800`).
pub const PON: u16 = 0x0800;
/// PMIC GPIO 5 of slave 0, volume up (0xC000 + (5 - 1) * 0x100).
pub const GPIO5: u16 = 0xC400;
/// The reboot reason: slave 0's RTC alarm data, where the stock kernel writes it (jlq-poweroff.c) and our U-Boot too.
pub const REBOOT_REASON: u16 = 0x6140;
/// The value the stock bootloader takes for "bootloader": it opens fastboot.
pub const REBOOT_BOOTLOADER: u8 = 3;

const KEYS: [Grant; 2] = [
    Grant { slave: 0, base: PON, length: 0x100, writes: &[] },
    Grant { slave: 0, base: GPIO5, length: 0x100, writes: &[] },
];
const REBOOT: [Grant; 1] = [Grant { slave: 0, base: REBOOT_REASON, length: 1, writes: &[REBOOT_BOOTLOADER] }];

/// The grants of `badge`; none for any badge not listed here, 0 among them.
pub fn grants(badge: u16) -> &'static [Grant] {
    match badge { BADGE_SUPPLY => &SUPPLY, BADGE_KEYS => &KEYS, BADGE_REBOOT_REASON => &REBOOT, _ => &[] }
}

pub fn may_read(badge: u16, slave: u8, address: u16) -> bool { grants(badge).iter().any(|g| g.holds(slave, address)) }

pub fn may_write(badge: u16, slave: u8, address: u16, value: u8) -> bool {
    grants(badge).iter().any(|g| g.holds(slave, address) && g.writes.contains(&value))
}
