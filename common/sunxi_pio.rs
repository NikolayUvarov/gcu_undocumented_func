// One pin of an Allwinner PIO or R_PIO (100004-MOB-0036): where its function, level, pull and edge live, as Linux's
// pinctrl-sunxi.c lays a bank out (0x24 bytes a bank; the external interrupts from 0x200, 0x20 a bank), for the H5's
// and the H616's. Each operation is one masked write of one register, so a driver given one pin touches only its bits.
// No `mind` here: init, a pin service and tests/sunxi_pio_host.rs include it.
#![allow(dead_code)]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Soc { H5, H616 }

/// Which controller: the main PIO (banks A-I) or the R_PIO (bank L first).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block { Pio, RPio }

/// A pin: its controller, its bank within that controller (0 the first) and its number in the bank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pin { pub block: Block, pub bank: u8, pub index: u8 }

/// A masked write: `mask` bits of register `offset` set to `value`'s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Masked { pub offset: usize, pub mask: u32, pub value: u32 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pull { None, Up, Down }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge { Rising, Falling, High, Low, Both }

const BANK: usize = 0x24;
const DATA: usize = 0x10;
const PULL: usize = 0x1C;
const EINT_CFG: usize = 0x200;
const EINT_CTL: usize = 0x210;
const EINT_STATUS: usize = 0x214;
const EINT_BANK: usize = 0x20;
/// The function that routes a pin to its bank's external interrupt.
pub const EINT_FUNCTION: u32 = 6;

/// "PA12", "PL0": the pin, on a SoC whose controllers hold that bank.
pub fn parse(soc: Soc, name: &str) -> Option<Pin> {
    let b = name.as_bytes();
    if b.len() < 3 || b[0] != b'P' { return None; }
    let index: u8 = name[2..].parse().ok().filter(|&i: &u8| i < 32)?;
    let (block, bank) = match b[1] { c @ b'A'..=b'I' => (Block::Pio, c - b'A'), c @ b'L'..=b'M' => (Block::RPio, c - b'L'), _ => return None };
    let banks: &[u8] = match (soc, block) { (Soc::H5, Block::Pio) => &[0, 2, 3, 4, 5, 6], (Soc::H616, Block::Pio) => &[0, 2, 3, 4, 5, 6, 7, 8], (_, Block::RPio) => &[0] };
    banks.contains(&bank).then_some(Pin { block, bank, index })
}

impl Pin {
    fn base(&self) -> usize { self.bank as usize * BANK }

    /// Its function: 0 input, 1 output, 2-5 the alternates, 6 the external interrupt, 7 off.
    pub fn function(&self, soc: Soc, f: u32) -> Masked {
        let shift = (self.index as u32 % 8) * 4;
        let field = if soc == Soc::H5 { 0x7 } else { 0xF };
        Masked { offset: self.base() + (self.index as usize / 8) * 4, mask: field << shift, value: (f & field) << shift }
    }

    /// Its level, driven when it is an output.
    pub fn level(&self, high: bool) -> Masked {
        Masked { offset: self.base() + DATA, mask: 1 << self.index, value: (high as u32) << self.index }
    }

    /// Where its level reads: (offset, bit).
    pub fn input(&self) -> (usize, u32) { (self.base() + DATA, self.index as u32) }

    pub fn pull(&self, p: Pull) -> Masked {
        let shift = (self.index as u32 % 16) * 2;
        let v = match p { Pull::None => 0, Pull::Up => 1, Pull::Down => 2 };
        Masked { offset: self.base() + PULL + (self.index as usize / 16) * 4, mask: 3 << shift, value: v << shift }
    }

    /// Its bank's number among the controller's interrupt banks, where its bank has an external interrupt.
    pub fn eint_bank(&self, soc: Soc) -> Option<usize> {
        let map: &[u8] = match (soc, self.block) { (Soc::H5, Block::Pio) => &[0, 5, 6], (Soc::H616, Block::Pio) => &[0, 2, 3, 4, 5, 6, 7, 8], (_, Block::RPio) => &[0] };
        map.iter().position(|&b| b == self.bank)
    }

    /// Its edge's configuration, its enable and its status bit (written 1 to clear), where it has one.
    pub fn edge(&self, soc: Soc, e: Edge) -> Option<(Masked, Masked, (usize, u32))> {
        let b = EINT_CFG + self.eint_bank(soc)? * EINT_BANK;
        let shift = (self.index as u32 % 8) * 4;
        let mode = match e { Edge::Rising => 0, Edge::Falling => 1, Edge::High => 2, Edge::Low => 3, Edge::Both => 4 };
        let cfg = Masked { offset: b + (self.index as usize / 8) * 4, mask: 0xF << shift, value: mode << shift };
        let ctl = Masked { offset: b - EINT_CFG + EINT_CTL, mask: 1 << self.index, value: 1 << self.index };
        Some((cfg, ctl, (b - EINT_CFG + EINT_STATUS, self.index as u32)))
    }
}
