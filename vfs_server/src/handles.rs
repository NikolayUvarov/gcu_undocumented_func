//! The table of open handles. A handle's number is its slot in the low byte and the count of that slot's uses above it:
//! a number whose handle was closed, by its client or by the server (a removed file), names nothing when the slot is
//! given again (000-KRN-0451). The count goes round after 16,777,216 uses of one slot.
use alloc::vec::Vec;

const SLOT_BITS: u32 = 8;
const SLOT_MASK: u32 = (1 << SLOT_BITS) - 1;

pub struct Handles<T> { slots: Vec<(u32, Option<T>)> }

impl<T> Handles<T> {
    pub fn new(count: usize) -> Self {
        assert!(count <= 1 << SLOT_BITS);
        Self { slots: (0..count).map(|_| (0, None)).collect() }
    }

    pub fn get(&self, id: u32) -> Option<&T> {
        let (uses, held) = self.slots.get((id & SLOT_MASK) as usize)?;
        held.as_ref().filter(|_| *uses == id >> SLOT_BITS)
    }

    pub fn full(&self) -> bool { self.slots.iter().all(|(_, held)| held.is_some()) }

    /// The new handle's number; None when every slot is taken.
    pub fn add(&mut self, handle: T) -> Option<u32> {
        let slot = self.slots.iter().position(|(_, held)| held.is_none())?;
        let (uses, held) = &mut self.slots[slot];
        *uses = (*uses + 1) & (u32::MAX >> SLOT_BITS);
        *held = Some(handle);
        Some(*uses << SLOT_BITS | slot as u32)
    }

    pub fn close(&mut self, id: u32) {
        if self.get(id).is_some() { self.slots[(id & SLOT_MASK) as usize].1 = None; }
    }

    /// Closes every handle that `over` names.
    pub fn close_all(&mut self, over: impl Fn(&T) -> bool) {
        for (_, held) in self.slots.iter_mut() { if held.as_ref().is_some_and(&over) { *held = None; } }
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> { self.slots.iter_mut().filter_map(|(_, held)| held.as_mut()) }
}
