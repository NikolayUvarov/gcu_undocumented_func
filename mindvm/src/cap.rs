//! Protected host capability table (`(generation << 32) | slot`), deterministic traps, and path sanitization (`MC-3.1`..`3.7`).

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

pub const ERR_INVALID: i32 = -1;
pub const ERR_DENIED: i32 = -2;
pub const ERR_NOT_FOUND: i32 = -3;
pub const ERR_READ_ONLY: i32 = -4;
pub const ERR_PATH_TRAVERSAL: i32 = -5;
pub const ERR_TOO_LARGE: i32 = -6;
pub const ERR_STATE: i32 = -7;
pub const ERR_FENCED: i32 = -8;
pub const ERR_IO: i32 = -9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapKind {
    AppCaps,
    Console,
    FsReadScope,
    FsWriteScope,
    StoreCap,
    NetFlow,
    UiWindow,
    Clock,
    MarainIso,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VmTrap {
    Unreachable,
    DivisionByZero,
    IntegerOverflow,
    InvalidConversionToInt,
    MemoryOutOfBounds,
    OutOfMemory,
    OutOfFuel,
    StackOverflow,
    TableOutOfBounds,
    IndirectCallTypeMismatch,
    ForgedHandle,
    KindMismatch { expected: CapKind, found: CapKind },
    StaleGeneration,
    RevokedCapability,
    WrongOwner,
    HandleLimitExceeded,
    GuestTrap(String),
}

impl fmt::Display for VmTrap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VmTrap::Unreachable => write!(f, "vm trap: unreachable instruction executed"),
            VmTrap::DivisionByZero => write!(f, "vm trap: integer division by zero"),
            VmTrap::IntegerOverflow => write!(f, "vm trap: integer division overflow"),
            VmTrap::InvalidConversionToInt => write!(f, "vm trap: invalid float-to-integer conversion"),
            VmTrap::MemoryOutOfBounds => write!(f, "vm trap: out-of-bounds linear memory access"),
            VmTrap::OutOfMemory => write!(f, "vm trap: linear memory page ceiling exceeded (MC-5.1)"),
            VmTrap::OutOfFuel => write!(f, "vm trap: deterministic instruction fuel exhausted (MC-5.1)"),
            VmTrap::StackOverflow => write!(f, "vm trap: call or operand stack depth exceeded (MC-5.1)"),
            VmTrap::TableOutOfBounds => write!(f, "vm trap: indirect call table index out of bounds"),
            VmTrap::IndirectCallTypeMismatch => write!(f, "vm trap: indirect call signature mismatch"),
            VmTrap::ForgedHandle => write!(f, "vm trap: forged or unallocated capability handle (MC-3.1)"),
            VmTrap::KindMismatch { expected, found } => write!(
                f,
                "vm trap: capability handle kind mismatch: expected {:?}, found {:?} (MC-3.7)",
                expected, found
            ),
            VmTrap::StaleGeneration => {
                write!(f, "vm trap: stale capability handle generation after close (MC-3.4)")
            }
            VmTrap::RevokedCapability => write!(f, "vm trap: capability handle has been revoked (MC-3.5)"),
            VmTrap::WrongOwner => write!(f, "vm trap: capability handle belongs to another actor (MC-3.1)"),
            VmTrap::HandleLimitExceeded => write!(f, "vm trap: host capability table slot quota exceeded (MC-5.1)"),
            VmTrap::GuestTrap(msg) => write!(f, "vm trap: {}", msg),
        }
    }
}

#[inline]
pub const fn pack_handle(slot: u32, generation: u32) -> u64 {
    ((generation as u64) << 32) | (slot as u64)
}

#[inline]
pub const fn unpack_handle(raw: u64) -> (u32, u32) {
    ((raw & 0xffff_ffff) as u32, (raw >> 32) as u32)
}

#[derive(Clone, Debug)]
struct CapSlot {
    occupied: bool,
    revoked: bool,
    generation: u32,
    owner: u32,
    kind: CapKind,
    resource_idx: u32,
    quota_left: u64,
}

#[derive(Clone, Debug)]
pub struct HostCapTable {
    slots: Vec<CapSlot>,
}

impl HostCapTable {
    pub fn new(max_handles: u32) -> Self {
        let cap = max_handles.clamp(1, 4096) as usize;
        let mut slots = Vec::with_capacity(cap);
        for _ in 0..cap {
            slots.push(CapSlot {
                occupied: false,
                revoked: false,
                generation: 1,
                owner: 0,
                kind: CapKind::AppCaps,
                resource_idx: 0,
                quota_left: 0,
            });
        }
        Self { slots }
    }

    pub fn mint(
        &mut self,
        owner: u32,
        kind: CapKind,
        resource_idx: u32,
        quota: u64,
    ) -> Result<u64, VmTrap> {
        for (idx, s) in self.slots.iter_mut().enumerate() {
            if !s.occupied {
                s.occupied = true;
                s.revoked = false;
                s.owner = owner;
                s.kind = kind;
                s.resource_idx = resource_idx;
                s.quota_left = quota;
                return Ok(pack_handle(idx as u32, s.generation));
            }
        }
        Err(VmTrap::HandleLimitExceeded)
    }

    fn check_slot_mut(&mut self, raw: u64, caller: u32) -> Result<&mut CapSlot, VmTrap> {
        let (slot, gen) = unpack_handle(raw);
        if gen == 0 {
            return Err(VmTrap::ForgedHandle);
        }
        let entry = self.slots.get_mut(slot as usize).ok_or(VmTrap::ForgedHandle)?;
        if !entry.occupied {
            if gen < entry.generation {
                return Err(VmTrap::StaleGeneration);
            }
            return Err(VmTrap::ForgedHandle);
        }
        if entry.generation != gen {
            return Err(VmTrap::StaleGeneration);
        }
        if entry.owner != caller {
            return Err(VmTrap::WrongOwner);
        }
        if entry.revoked {
            return Err(VmTrap::RevokedCapability);
        }
        Ok(entry)
    }

    pub fn validate(
        &mut self,
        raw: u64,
        caller: u32,
        expected: CapKind,
        cost: u64,
    ) -> Result<u32, VmTrap> {
        let entry = self.check_slot_mut(raw, caller)?;
        if entry.kind != expected {
            return Err(VmTrap::KindMismatch {
                expected,
                found: entry.kind,
            });
        }
        if cost > 0 {
            if entry.quota_left < cost {
                return Err(VmTrap::RevokedCapability);
            }
            entry.quota_left -= cost;
        }
        Ok(entry.resource_idx)
    }

    /// Validates an FS scope handle: returns `(mount_index, is_writable)`.
    /// Passing a non-FS handle (e.g. `UiWindow` or `StoreCap`) traps with `VmTrap::KindMismatch` (`MV-N06`).
    pub fn validate_fs(&mut self, raw: u64, caller: u32, cost: u64) -> Result<(u32, bool), VmTrap> {
        let entry = self.check_slot_mut(raw, caller)?;
        let writable = match entry.kind {
            CapKind::FsReadScope => false,
            CapKind::FsWriteScope => true,
            other => {
                return Err(VmTrap::KindMismatch {
                    expected: CapKind::FsReadScope,
                    found: other,
                })
            }
        };
        if cost > 0 {
            if entry.quota_left < cost {
                return Err(VmTrap::RevokedCapability);
            }
            entry.quota_left -= cost;
        }
        Ok((entry.resource_idx, writable))
    }

    pub fn close(&mut self, raw: u64, caller: u32) -> Result<CapKind, VmTrap> {
        let entry = self.check_slot_mut(raw, caller)?;
        if entry.kind == CapKind::AppCaps {
            // Root AppCaps may also be closed if explicitly dropped by guest.
        }
        let kind = entry.kind;
        entry.occupied = false;
        entry.revoked = false;
        entry.generation = entry.generation.saturating_add(1).max(2);
        Ok(kind)
    }

    pub fn revoke(&mut self, raw: u64) -> bool {
        let (slot, gen) = unpack_handle(raw);
        let Some(entry) = self.slots.get_mut(slot as usize) else {
            return false;
        };
        if entry.occupied && entry.generation == gen {
            entry.revoked = true;
            true
        } else {
            false
        }
    }
}

/// Strictly validates a guest-supplied relative VFS/Asset path (`MV-N12`).
/// Rejects empty paths (unless `allow_empty` for root listing), leading/trailing `/`, `\`, `:`, NUL/control bytes,
/// `.` and `..` traversal components, and duplicate `//` separators.
pub fn sanitize_rel_path(path: &str, allow_empty: bool) -> Result<&str, i32> {
    if path.is_empty() {
        return if allow_empty {
            Ok("")
        } else {
            Err(ERR_INVALID)
        };
    }
    if path.len() > 240 {
        return Err(ERR_TOO_LARGE);
    }
    let bytes = path.as_bytes();
    if bytes[0] == b'/' || bytes[bytes.len() - 1] == b'/' {
        return Err(ERR_PATH_TRAVERSAL);
    }
    for &b in bytes {
        if b < 0x20 || b == 0x7f || b == b'\\' || b == b':' {
            return Err(ERR_PATH_TRAVERSAL);
        }
    }
    for seg in path.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(ERR_PATH_TRAVERSAL);
        }
    }
    Ok(path)
}
