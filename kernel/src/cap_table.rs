// A task's capability table. It counts its entries that name memory, so that the two walks over every task's table, made for
// each buffer a call carries (`sealed`, `referenced`), pass by the many that hold none. Only `set` changes an entry.
use alloc::vec::Vec;
use core::alloc::Allocator;

pub trait Names: Copy { fn memory(&self) -> bool; }
pub struct Caps<C, A: Allocator> { slots: Vec<Option<C>, A>, memory: usize }

impl<C: Names, A: Allocator> Caps<C, A> {
    pub fn new_in(frames: A) -> Self { Self { slots: Vec::new_in(frames), memory: 0 } }
    pub fn grow(&mut self, more: usize) -> bool { let room = self.slots.try_reserve_exact(more).is_ok(); if room { self.slots.resize(self.slots.len() + more, None); } room }
    pub fn capacity(&self) -> usize { self.slots.capacity() }
    pub fn set(&mut self, index: usize, cap: Option<C>) {
        let names = |cap: &Option<C>| cap.as_ref().is_some_and(C::memory) as usize;
        self.memory = self.memory + names(&cap) - names(&self.slots[index]);
        self.slots[index] = cap;
    }
    pub fn naming_memory(&self) -> impl Iterator<Item = &C> { self.slots.iter().flatten().filter(|c| c.memory()).take(self.memory) }
}
impl<C, A: Allocator> core::ops::Deref for Caps<C, A> { type Target = [Option<C>]; fn deref(&self) -> &[Option<C>] { &self.slots } }
