//! A733 scratch partition protocol for the controller model only (205-MOB-0025).
use crate::{card, host::{Bus, Clock, Host}, partition::{self, Id, Kind, Scheme, SECTOR}};

// The operator supplies the whole expected layout independently of the medium.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub cid: u128,
    pub sectors: u64,
    pub signature: u32,
    pub start: u64,
    pub nonce: [u8; 16],
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error { Card, Layout, Marker, Contents, Io(card::Error) }

// An explicitly marked four-sector test partition: first guard, two test sectors, last guard.
pub const COUNT: u64 = 4;
const ROOT: u64 = 65536;
const TEST_TYPE: u8 = 0xDA;

impl Target {
    fn matches(&self, card: &card::Card) -> bool {
        self.cid != 0 && self.cid == card.cid && card.blocks && !card.protected && !card.high_speed
            && self.sectors == card.sectors && card::sectors(card.csd) == Some(self.sectors)
            && !card::write_protected(card.csd) && self.nonce != [0; 16] && self.signature != 0
            && self.start > ROOT && self.start.checked_add(COUNT) == Some(self.sectors)
    }

    fn layout(&self, mbr: &[u8; SECTOR]) -> bool {
        if !matches!(mbr[446], 0 | 0x80) || mbr[450] != 0x83 || mbr[466] != TEST_TYPE
            || mbr[462] != 0 || mbr[478..510] != [0; 32] {
            return false;
        }
        let table = partition::read_table(self.sectors, &mut |lba, out| {
            if lba != 0 { return false; }
            *out = *mbr;
            true
        });
        if table.scheme != Scheme::Mbr || table.left_out != 0 || table.problem.is_some() { return false; }
        let mut entries = table.partitions();
        let (Some(root), Some(area), None) = (entries.next(), entries.next(), entries.next()) else { return false; };
        root.first == ROOT && root.kind == Kind::Mbr(0x83) && root.first + root.count == self.start
            && area.kind == Kind::Mbr(TEST_TYPE) && area.first == self.start && area.count == COUNT
            && area.id == Id::Mbr { signature: self.signature, number: 2 }
    }

    pub fn marker(&self, index: u8) -> [u8; SECTOR] {
        let mut bytes = [0; SECTOR];
        bytes[..16].copy_from_slice(b"MIND-SD-TEST-v1\0");
        bytes[16..32].copy_from_slice(&self.cid.to_le_bytes());
        bytes[32..40].copy_from_slice(&self.start.to_le_bytes());
        bytes[40..56].copy_from_slice(&self.nonce);
        bytes[56] = index;
        bytes[57..61].copy_from_slice(&self.signature.to_le_bytes());
        bytes
    }

    fn inspect<B: Bus, C: Clock>(&self, host: &mut Host<B, C>, card: &card::Card, value: &[u8; 2 * SECTOR]) -> Result<(), Error> {
        if !host.conservative_sdr() || !self.matches(card) { return Err(Error::Card); }
        let mut bytes = [0; SECTOR];
        card::read(host, card, 0, 1, &mut bytes).map_err(Error::Io)?;
        if !self.layout(&bytes) { return Err(Error::Layout); }
        for i in [0, 3] {
            card::read(host, card, self.start + i, 1, &mut bytes).map_err(Error::Io)?;
            if bytes != self.marker(i as u8) { return Err(Error::Marker); }
        }
        let mut pair = [0; 2 * SECTOR];
        card::read(host, card, self.start + 1, 2, &mut pair).map_err(Error::Io)?;
        if &pair != value { return Err(Error::Contents); }
        Ok(())
    }

    fn pattern(&self) -> [u8; 2 * SECTOR] {
        let mut pair = [0; 2 * SECTOR];
        pair[..SECTOR].copy_from_slice(&self.marker(1));
        pair[SECTOR..].copy_from_slice(&self.marker(2));
        pair
    }

    pub fn check<B: Bus, C: Clock>(&self, host: &mut Host<B, C>, card: &card::Card) -> Result<(), Error> {
        self.inspect(host, card, &self.pattern())
    }

    // Never retry a failed or ambiguous write. A subsequent boot uses check() only.
    pub fn run<B: Bus, C: Clock>(&self, host: &mut Host<B, C>, card: &card::Card) -> Result<(), Error> {
        self.inspect(host, card, &[0; 2 * SECTOR])?;
        card::write(host, card, self.start + 1, 2, &self.pattern()).map_err(Error::Io)?;
        self.check(host, card)
    }
}
