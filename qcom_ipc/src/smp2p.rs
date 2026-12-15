//! Qualcomm SMP2P (Shared Memory Point-to-Point) state machine over SMEM items (100005-MOB-0045).
//! Matches the `$SMP` v1 wire format (340 bytes payload, padded to 0x158 in SMEM as confirmed in JR510 `pil4.out` item 435).
//! Note JR510 DT order: `qcom,smem = <435 428>`, where 435 is inbound (modem -> AP) and 428 is outbound (AP -> modem).
#![allow(dead_code)]

use crate::shm::{Doorbell, Shared};

pub const MAGIC: u32 = 0x504D_5324; // "$SMP"
pub const VERSION: u8 = 1;
pub const FEATURE_SSR_ACK: u32 = 1 << 0;
pub const FLAG_RESTART_DONE: u32 = 1 << 0;
pub const FLAG_RESTART_ACK: u32 = 1 << 1;

pub const MAX_ENTRIES: usize = 16;
pub const NAME_LEN: usize = 16;
pub const ENTRY_SIZE: usize = 20;
pub const HEADER_SIZE: usize = 20;
pub const ITEM_SIZE: usize = HEADER_SIZE + MAX_ENTRIES * ENTRY_SIZE; // 340 = 0x154, align8 = 0x158

const OFF_MAGIC: usize = 0;
const OFF_VER_FEAT: usize = 4;
const OFF_PIDS: usize = 8;
const OFF_COUNTS: usize = 12;
const OFF_FLAGS: usize = 16;
const OFF_ENTRIES: usize = 20;

/// One observed inbound bit-field change on a named SMP2P entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InboundChange {
    pub name: [u8; NAME_LEN],
    pub name_len: usize,
    pub old: u32,
    pub new: u32,
}

impl InboundChange {
    pub fn name_bytes(&self) -> &[u8] { &self.name[..self.name_len] }
    pub fn raised(&self) -> u32 { self.new & !self.old }
    pub fn cleared(&self) -> u32 { !self.new & self.old }
}

/// One named outbound entry slot index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutEntry(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    TooSmall,
    TableFull,
    BadName,
    OutOfRange,
}

#[derive(Clone, Copy)]
struct ShadowEntry {
    name: [u8; NAME_LEN],
    name_len: usize,
    value: u32,
    valid: bool,
}

impl ShadowEntry {
    const EMPTY: Self = Self { name: [0; NAME_LEN], name_len: 0, value: 0, valid: false };
}

/// SMP2P endpoint managing one outbound SMEM item (AP -> remote) and one inbound SMEM item (remote -> AP).
pub struct Smp2p<D: Doorbell> {
    out_offset: usize,
    in_offset: Option<usize>,
    local_pid: u16,
    remote_pid: u16,
    out_entries: [ShadowEntry; MAX_ENTRIES],
    out_count: usize,
    in_entries: [ShadowEntry; MAX_ENTRIES],
    in_count: usize,
    local_flags: u32,
    remote_negotiated: bool,
    pub door: D,
}

impl<D: Doorbell> Smp2p<D> {
    /// Initializes the outbound `$SMP` item in `shm` with version written last, and rings `door`.
    pub fn init(
        shm: &mut impl Shared,
        out_offset: usize,
        in_offset: Option<usize>,
        local_pid: u16,
        remote_pid: u16,
        door: D,
    ) -> Result<Self, Error> {
        Self::init_entries(shm, out_offset, in_offset, local_pid, remote_pid, door, &[])
    }

    /// Publish both AP entries before notifying MPSS, including the IPA ready bit used during modem boot.
    pub fn jr510(shm: &mut impl Shared, out: usize, input: usize, door: D) -> Result<Self, Error> {
        Self::init_entries(shm, out, Some(input), crate::smem::HOST_APPS, crate::smem::HOST_MODEM,
            door, &[(b"master-kernel", 0), (b"ipa", 1)])
    }

    fn init_entries(
        shm: &mut impl Shared, out_offset: usize, in_offset: Option<usize>, local_pid: u16, remote_pid: u16,
        mut door: D, initial: &[(&[u8], u32)],
    ) -> Result<Self, Error> {
        let fits = |at: usize| at % 4 == 0 && at.checked_add(ITEM_SIZE).is_some_and(|end| end <= shm.len());
        if !fits(out_offset) || in_offset.is_some_and(|p| !fits(p) || p.abs_diff(out_offset) < ITEM_SIZE) {
            return Err(Error::TooSmall);
        }
        let mut entries = [ShadowEntry::EMPTY; MAX_ENTRIES];
        shm.zero(out_offset, ITEM_SIZE);
        shm.write32(out_offset + OFF_MAGIC, MAGIC);
        shm.write32(out_offset + OFF_PIDS, (local_pid as u32) | ((remote_pid as u32) << 16));
        for (i, &(name, value)) in initial.iter().enumerate() {
            let at = out_offset + OFF_ENTRIES + i * ENTRY_SIZE;
            let entry = &mut entries[i];
            entry.name[..name.len()].copy_from_slice(name);
            entry.name_len = name.len();
            entry.value = value;
            entry.valid = true;
            shm.write_bytes(at, &entry.name);
            shm.write32(at + NAME_LEN, value);
        }
        shm.write32(out_offset + OFF_COUNTS, MAX_ENTRIES as u32 | (initial.len() as u32) << 16);
        shm.write32(out_offset + OFF_FLAGS, 0);
        // Write version + features last so the peer never sees a half-built header.
        core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
        shm.write32(out_offset + OFF_VER_FEAT, (VERSION as u32) | (FEATURE_SSR_ACK << 8));
        core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
        door.ring();
        Ok(Self {
            out_offset,
            in_offset,
            local_pid,
            remote_pid,
            out_entries: entries,
            out_count: initial.len(),
            in_entries: [ShadowEntry::EMPTY; MAX_ENTRIES],
            in_count: 0,
            local_flags: 0,
            remote_negotiated: false,
            door,
        })
    }

    /// Attaches the inbound SMEM item once the remote processor has created it.
    pub fn set_inbound(&mut self, in_offset: usize, shm_len: usize) -> Result<(), Error> {
        if in_offset % 4 != 0 || in_offset.abs_diff(self.out_offset) < ITEM_SIZE ||
            in_offset.checked_add(ITEM_SIZE).is_none_or(|end| end > shm_len) {
            return Err(Error::TooSmall);
        }
        self.in_offset = Some(in_offset);
        Ok(())
    }

    /// Registers a named outbound entry (e.g. `b"master-kernel"`) with initial value 0.
    pub fn add_outbound(&mut self, shm: &mut impl Shared, name: &[u8]) -> Result<OutEntry, Error> {
        if name.is_empty() || name.len() > NAME_LEN { return Err(Error::BadName); }
        if let Some(idx) = (0..self.out_count).find(|&i| &self.out_entries[i].name[..self.out_entries[i].name_len] == name) {
            return Ok(OutEntry(idx));
        }
        if self.out_count >= MAX_ENTRIES { return Err(Error::TableFull); }
        let idx = self.out_count;
        let mut buf = [0u8; NAME_LEN];
        buf[..name.len()].copy_from_slice(name);
        let entry_off = self.out_offset + OFF_ENTRIES + idx * ENTRY_SIZE;
        shm.write_bytes(entry_off, &buf);
        shm.write32(entry_off + NAME_LEN, 0);
        self.out_entries[idx] = ShadowEntry { name: buf, name_len: name.len(), value: 0, valid: true };
        self.out_count += 1;
        core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
        shm.write32(
            self.out_offset + OFF_COUNTS,
            (MAX_ENTRIES as u32) | ((self.out_count as u32) << 16),
        );
        self.door.ring();
        Ok(OutEntry(idx))
    }

    /// Updates an outbound entry's bits (`(old & !clear) | set`) and rings the doorbell if changed.
    pub fn update_outbound(&mut self, shm: &mut impl Shared, entry: OutEntry, set: u32, clear: u32) -> Result<u32, Error> {
        if entry.0 >= self.out_count { return Err(Error::OutOfRange); }
        let old = self.out_entries[entry.0].value;
        let new = (old & !clear) | set;
        if new != old {
            let entry_off = self.out_offset + OFF_ENTRIES + entry.0 * ENTRY_SIZE;
            shm.write32(entry_off + NAME_LEN, new);
            self.out_entries[entry.0].value = new;
            core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
            self.door.ring();
        }
        Ok(new)
    }

    /// Polls the inbound `$SMP` item: handles SSR-ACK handshake and collects bit changes into `changes`.
    /// Returns the number of changed entries written into `changes`.
    pub fn poll(&mut self, shm: &mut impl Shared, changes: &mut [InboundChange]) -> usize {
        let Some(in_off) = self.in_offset else { return 0 };
        if shm.read32(in_off + OFF_MAGIC) != MAGIC { return 0; }
        let ver_feat = shm.read32(in_off + OFF_VER_FEAT);
        if (ver_feat & 0xFF) as u8 != VERSION { return 0; }
        let features = ver_feat >> 8;

        // Negotiate SSR-ACK: mirror peer's RESTART_DONE into our RESTART_ACK when peer supports SSR-ACK.
        if features & FEATURE_SSR_ACK != 0 {
            let peer_flags = shm.read32(in_off + OFF_FLAGS);
            let peer_done = (peer_flags & FLAG_RESTART_DONE) != 0;
            let our_ack = (self.local_flags & FLAG_RESTART_ACK) != 0;
            if peer_done != our_ack {
                if peer_done { self.local_flags |= FLAG_RESTART_ACK; }
                else { self.local_flags &= !FLAG_RESTART_ACK; }
                shm.write32(self.out_offset + OFF_FLAGS, self.local_flags);
                self.door.ring();
            }
            self.remote_negotiated = true;
        }

        let counts = shm.read32(in_off + OFF_COUNTS);
        let total = ((counts & 0xFFFF) as usize).min(MAX_ENTRIES);
        let valid = ((counts >> 16) as usize).min(total);
        let mut emitted = 0;

        for i in 0..valid {
            let entry_off = in_off + OFF_ENTRIES + i * ENTRY_SIZE;
            let mut raw_name = [0u8; NAME_LEN];
            shm.read_bytes(entry_off, &mut raw_name);
            let name_len = raw_name.iter().position(|&b| b == 0).unwrap_or(NAME_LEN);
            let val = shm.read32(entry_off + NAME_LEN);
            let prev = self.in_entries[i];
            let changed = !prev.valid || prev.name != raw_name || prev.value != val;
            if changed {
                let old = if prev.valid { prev.value } else { 0 };
                self.in_entries[i] = ShadowEntry { name: raw_name, name_len, value: val, valid: true };
                if val != old && emitted < changes.len() {
                    changes[emitted] = InboundChange { name: raw_name, name_len, old, new: val };
                    emitted += 1;
                }
            }
        }
        self.in_count = valid;
        emitted
    }

    // MPSS readiness and proxy unvote (0x6) are normal. Bit zero signals ERR_FATAL.
    pub fn jr510_fatal(&self) -> bool {
        self.inbound_value(b"slave-kernel").unwrap_or(0) & 1 != 0 ||
            self.inbound_value(b"wlan").unwrap_or(0) & 3 != 0
    }

    /// Reads the last observed value of a named inbound entry (e.g. `b"wlan"` or `b"slave-kernel"`).
    pub fn inbound_value(&self, name: &[u8]) -> Option<u32> {
        (0..self.in_count)
            .find(|&i| self.in_entries[i].valid && &self.in_entries[i].name[..self.in_entries[i].name_len] == name)
            .map(|i| self.in_entries[i].value)
    }

    pub fn ssr_ack_negotiated(&self) -> bool { self.remote_negotiated }
}
