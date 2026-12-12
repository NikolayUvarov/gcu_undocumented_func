// What a handle may change (its zone), and the zone of each name below a directory by the client's badge; kept apart
// from the server for the host tests (tests/vfs_zone_host.rs).
use crate::fat::same_name;
use super::{BADGE_EFFECTOR, BADGE_EFFECTOR_GW, BADGE_KEYSTORE, BADGE_NETPOLICY, BADGE_OWNERS, BADGE_TIMED, BADGE_UPDATE}; // libmind's (mind::fs)

/// What a handle may change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone { ReadOnly, Writable, BootRoot, BootReadOnly, System, RamRoot, RamReadOnly, RamSystem, Hidden, Slots, Record }

/// The private directories of each reserved `system/`, each with the only badge that may open, read or write it;
/// `own` holds the programs' own directories, which only the loader opens and scopes, one to each (000-KRN-0170);
/// `timed` the network time's floor (111-KRN-0206); `updater` the key file the updater trusts (351-UPD-0027).
pub const PRIVATE: [(&str, u16); 7] = [("keystore", BADGE_KEYSTORE), ("netpolicy", BADGE_NETPOLICY), ("effector", BADGE_EFFECTOR), ("effector_gw", BADGE_EFFECTOR_GW), ("own", BADGE_OWNERS),
                                      ("timed", BADGE_TIMED), ("updater", BADGE_UPDATE)];

/// A boot record's size: it is written whole, in place (docs/update/slots.md).
pub const RECORD: u32 = 512;

impl Zone {
    // The volume name comes from the mount table.
    pub fn root(volume: &str, user: bool) -> Self {
        match volume {
            "" if user => Zone::BootRoot,
            "" => Zone::BootReadOnly,
            "ram" if user => Zone::RamRoot,
            "ram" => Zone::RamReadOnly,
            "models" => Zone::ReadOnly,
            _ if user => Zone::Writable,
            _ => Zone::ReadOnly,
        }
    }

    // A scoped root must still apply its restrictions to children.
    pub fn scope(self, writable: bool) -> Self {
        match self {
            Zone::Writable | Zone::RamRoot if writable => self,
            Zone::RamRoot | Zone::RamReadOnly => Zone::RamReadOnly,
            Zone::BootRoot | Zone::BootReadOnly => Zone::BootReadOnly,
            Zone::System | Zone::RamSystem => self,
            _ => Zone::ReadOnly,
        }
    }

    pub fn visible(self, name: &str, badge: u16) -> bool {
        self != Zone::RamSystem || self.below(name, badge, None) != Zone::Hidden
    }

    /// The zone of `name` below a directory of this zone, for a client with `badge`. `inactive` is the slot the system
    /// did not boot from ("A" or "B"), None when it booted from the volume's root. Below the boot root `data` is the
    /// user's to write and `system` holds private directories; below `system` everything is hidden but the client's
    /// own. The update badge sees `MIND` as the slots' directory (351-UPD-0008): the inactive slot is writable there,
    /// the boot records only in place, and the running slot is read-only like everything else.
    pub fn below(self, name: &str, badge: u16, inactive: Option<&str>) -> Zone {
        match self {
            Zone::BootRoot if same_name(name, "data") => Zone::Writable,
            Zone::BootRoot | Zone::BootReadOnly if same_name(name, "system") => Zone::System,
            Zone::BootReadOnly if badge == BADGE_UPDATE && inactive.is_some() && same_name(name, "MIND") => Zone::Slots,
            Zone::BootRoot | Zone::BootReadOnly => Zone::ReadOnly,
            Zone::RamRoot | Zone::RamReadOnly if same_name(name, "system") => Zone::RamSystem,
            Zone::RamRoot => Zone::Writable,
            Zone::RamReadOnly => Zone::ReadOnly,
            Zone::System | Zone::RamSystem => match PRIVATE.iter().find(|(dir, _)| same_name(name, dir)) {
                Some(&(_, owner)) if owner == badge => Zone::Writable,
                _ => Zone::Hidden,
            },
            Zone::Slots if inactive.is_some_and(|slot| same_name(name, slot)) => Zone::Writable,
            Zone::Slots if same_name(name, "BOOT0") || same_name(name, "BOOT1") => Zone::Record,
            Zone::Slots | Zone::Record => Zone::ReadOnly,
            zone => zone,
        }
    }
}

