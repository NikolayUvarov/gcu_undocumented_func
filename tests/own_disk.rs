//! A program's own directory in memory, for the host tests of what is kept there of a document that was not saved:
//! tests/write_screen_host.rs and tests/calc_screen_host.rs.
use crate::unsaved::{Own, Stamp};
use std::collections::BTreeMap;

/// The program's own directory in memory, and the files as the system tells of them. After `power` more steps (a byte written,
/// a file made, flushed or removed) nothing reaches it any more; a write fails once it holds `room` bytes.
#[derive(Clone, Default)]
pub struct Disk { pub files: BTreeMap<String, Vec<u8>>, pub open: Option<String>, pub stamps: BTreeMap<String, (u32, u32)>, pub room: Option<usize>, pub power: Option<usize>, pub steps: usize, pub fresh: bool, pub time: u32 }
impl Disk {
    fn step(&mut self) -> bool { self.steps += 1; if let Some(power) = &mut self.power { if *power == 0 { return false; } *power -= 1; } true }
    pub fn records(&self) -> Vec<&str> { self.files.keys().map(String::as_str).filter(|name| name.ends_with(".kept")).collect() }
}
impl Own for Disk {
    fn names(&mut self) -> Vec<(String, bool)> { self.files.keys().map(|name| (name.clone(), !self.fresh)).collect() }
    fn read(&mut self, name: &str, at: usize, out: &mut [u8]) -> usize {
        let Some(bytes) = self.files.get(name) else { return 0 };
        let n = out.len().min(bytes.len().saturating_sub(at));
        out[..n].copy_from_slice(&bytes[at.min(bytes.len())..][..n]);
        n
    }
    fn create(&mut self, name: &str) -> Result<(), String> {
        assert!(self.open.is_none() && !self.files.contains_key(name), "{name}: {:?}", self.open);
        if self.step() { self.files.insert(name.into(), Vec::new()); }
        self.open = Some(name.into());
        Ok(())
    }
    fn write(&mut self, at: usize, part: &[u8]) -> Result<(), String> {
        let name = self.open.clone().unwrap();
        if self.room.is_some_and(|room| self.files.values().map(Vec::len).sum::<usize>() + part.len() > room) { return Err("the disk is full".into()); }
        for (nth, &byte) in part.iter().enumerate() {
            if !self.step() { continue; }
            let file = self.files.get_mut(&name).unwrap();
            assert_eq!(file.len(), at + nth);
            file.push(byte);
        }
        Ok(())
    }
    fn finish(&mut self) -> Result<(), String> { self.step(); self.open = None; Ok(()) }
    fn remove(&mut self, name: &str) { assert_ne!(self.open.as_deref(), Some(name)); if self.step() { self.files.remove(name); } }
    fn put(&mut self, name: &str, text: &[u8]) -> Result<(), String> {
        if self.room == Some(0) { return Err("the disk is full".into()); }
        if self.step() { self.files.insert(name.into(), text.to_vec()); }
        Ok(())
    }
    fn stamp(&mut self, path: &str) -> Option<Stamp> { Some(self.stamps.get(path).copied()) }
    fn now(&mut self) -> u32 { self.time += 1; self.time }
}
