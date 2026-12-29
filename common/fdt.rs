#![allow(dead_code)]
// A flattened device tree (the Devicetree Specification 0.4, chapter 5), read in place, and the board it describes
// (100000-PRT-0009): read by the aarch64 kernel when the firmware gives no ACPI (U-Boot, Tow-Boot on the PinePhone), by
// the bootloader for its console, and by the host tests. Pure: the blob's bytes in, no I/O and no allocation. The blob
// is the firmware's, so untrusted: every offset is bounds-checked, and a malformed tree yields nothing, never a panic.

pub const MAGIC: u32 = 0xd00d_feed;
/// Nodes deeper than this end the walk: the tree is not read below them.
pub const MAX_DEPTH: usize = 16;
const BEGIN_NODE: u32 = 1;
const END_NODE: u32 = 2;
const PROP: u32 = 3;
const NOP: u32 = 4;
const END: u32 = 9;
const HEADER: usize = 40;

fn be32(s: &[u8], at: usize) -> Option<u32> { Some(u32::from_be_bytes(s.get(at..at.checked_add(4)?)?.try_into().ok()?)) }
fn be64(s: &[u8], at: usize) -> Option<u64> { Some(u64::from_be_bytes(s.get(at..at.checked_add(8)?)?.try_into().ok()?)) }
fn align4(n: usize) -> Option<usize> { Some(n.checked_add(3)? & !3) }
fn cstr(s: &[u8], at: usize) -> Option<&[u8]> { let rest = s.get(at..)?; Some(&rest[..rest.iter().position(|&b| b == 0)?]) }
// A number of `cells` 32-bit cells (none, one or two) at `at`.
fn cells_at(s: &[u8], at: usize, cells: u32) -> Option<u64> {
    match cells { 0 => Some(0), 1 => be32(s, at).map(u64::from), 2 => be64(s, at), _ => None }
}

/// The blob's size from its header, for a caller that has mapped only the header so far.
pub fn total_size(header: &[u8]) -> Option<usize> { (be32(header, 0)? == MAGIC).then(|| be32(header, 4))?.map(|n| n as usize) }

#[derive(Clone, Copy)]
pub struct Tree<'a> {
    structure: &'a [u8],
    strings: &'a [u8],
    reservations: &'a [u8],
    /// The header's version (17) and the boot CPU's physical ID.
    pub version: u32,
    pub boot_cpu: u32,
    /// The blob's size, from its header.
    pub size: usize,
}

#[derive(Clone, Copy)]
enum Token<'a> { Begin(&'a [u8]), End, Prop(&'a [u8], &'a [u8]), Nop, Finish }

impl<'a> Tree<'a> {
    /// The tree in `blob`, which may run past it: a header of version 17 (or one compatible with it) whose blocks lie
    /// within its size and within `blob`. None for anything else.
    pub fn open(blob: &'a [u8]) -> Option<Tree<'a>> {
        if be32(blob, 0)? != MAGIC { return None; }
        let size = be32(blob, 4)? as usize;
        let (version, compatible) = (be32(blob, 20)?, be32(blob, 24)?);
        if size < HEADER || size > blob.len() || version < 17 || compatible > 17 { return None; }
        let blob = &blob[..size];
        let block = |offset: usize, len: usize| blob.get(be32(blob, offset)? as usize..)?.get(..be32(blob, len)? as usize);
        let structure = block(8, 36)?;
        let strings = block(12, 32)?;
        let reservations = blob.get(be32(blob, 16)? as usize..)?;
        let reservations = &reservations[..reservations.len().min(64 * 16)];
        if be32(blob, 8)? % 4 != 0 || be32(blob, 16)? % 8 != 0 { return None; }
        Some(Tree { structure, strings, reservations, version, boot_cpu: be32(blob, 28)?, size })
    }

    /// For loaders that must check every reservation, require ordered blocks, the terminator and the whole structure.
    pub fn open_checked(blob: &'a [u8]) -> Option<Tree<'a>> {
        let mut tree = Self::open(blob)?;
        let (reserve, nodes, strings) = (be32(blob, 16)? as usize, be32(blob, 8)? as usize, be32(blob, 12)? as usize);
        if reserve < HEADER || nodes.checked_add(tree.structure.len())? > strings { return None; }
        let block = blob.get(reserve..nodes)?;
        let count = block.chunks_exact(16).position(|entry| entry == [0; 16])?;
        tree.reservations = &block[..count * 16];
        tree.walk_inner::<true>(|_| true).then_some(tree)
    }

    fn token(&self, at: usize) -> Option<(Token<'a>, usize)> {
        let s = self.structure;
        let body = at.checked_add(4)?;
        match be32(s, at)? {
            BEGIN_NODE => { let name = cstr(s, body)?; Some((Token::Begin(name), align4(body + name.len() + 1)?)) }
            END_NODE => Some((Token::End, body)),
            PROP => {
                let (len, name) = (be32(s, body)? as usize, be32(s, body + 4)? as usize);
                let start = body.checked_add(8)?;
                let value = s.get(start..start.checked_add(len)?)?;
                Some((Token::Prop(cstr(self.strings, name)?, value), align4(start + len)?))
            }
            NOP => Some((Token::Nop, body)),
            END => Some((Token::Finish, body)),
            _ => None,
        }
    }

    /// Calls `each` with every node, the root first, in the blob's order, until it answers false. False when the
    /// structure block is malformed (or deeper than MAX_DEPTH) before the walk ended; the nodes before it were seen.
    pub fn walk(&self, each: impl FnMut(&Node<'a>) -> bool) -> bool { self.walk_inner::<false>(each) }

    fn walk_inner<const CHECKED: bool>(&self, mut each: impl FnMut(&Node<'a>) -> bool) -> bool {
        let (mut at, mut depth, mut up, mut started) = (0usize, 0usize, [0usize; MAX_DEPTH], false);
        let mut properties = false;
        loop {
            let Some((token, next)) = self.token(at) else { return false };
            match token {
                Token::Begin(name) => {
                    if (started && depth == 0) || depth >= MAX_DEPTH { return false; }
                    if CHECKED && (name.is_empty() != (depth == 0) || name.contains(&b'/')) { return false; }
                    let node = Node { tree: *self, at, depth, up };
                    up[depth] = at;
                    depth += 1;
                    started = true;
                    properties = true;
                    if !each(&node) { return true; }
                }
                Token::End => {
                    if depth == 0 { return false; }
                    depth -= 1;
                    properties = false;
                    if !CHECKED && depth == 0 { return true; }
                }
                Token::Prop(name, _) => { if depth == 0 || (CHECKED && (!properties || name.is_empty())) { return false; } }
                Token::Nop => {}
                Token::Finish => return CHECKED && started && depth == 0 && next == self.structure.len(),
            }
            at = next;
        }
    }

    /// The first node `test` accepts.
    pub fn find(&self, mut test: impl FnMut(&Node<'a>) -> bool) -> Option<Node<'a>> {
        let mut found = None;
        self.walk(|node| { if test(node) { found = Some(*node); false } else { true } });
        found
    }

    /// The node at `path` ("/soc/serial@1c28000"); a part without a unit address matches a name that has one.
    pub fn at_path(&self, path: &[u8]) -> Option<Node<'a>> {
        if path.first() != Some(&b'/') { return None; }
        let parts = || path.split(|&b| b == b'/').filter(|p| !p.is_empty());
        let count = parts().count();
        self.find(|node| node.depth == count && parts().enumerate().all(|(i, part)| node.ancestor(i + 1).is_some_and(|a| a.named(part))))
    }

    /// The node whose `phandle` is `handle`.
    pub fn by_phandle(&self, handle: u32) -> Option<Node<'a>> {
        self.find(|node| node.u32("phandle").or_else(|| node.u32("linux,phandle")) == Some(handle))
    }

    /// The node an alias of `/aliases` names, or the path itself when it starts with `/`.
    pub fn resolve(&self, name: &[u8]) -> Option<Node<'a>> {
        if name.first() == Some(&b'/') { return self.at_path(name); }
        let path = self.at_path(b"/aliases")?.props().find(|(n, _)| *n == name).map(|(_, v)| v)?;
        let path = &path[..path.iter().position(|&b| b == 0)?];
        (path.first() == Some(&b'/')).then(|| self.at_path(path))?
    }

    /// Whether neither explicit console property is present; malformed choices never select a fallback.
    pub fn stdout_uses_serial0(&self) -> bool {
        self.at_path(b"/chosen").is_none_or(|n| !n.has("stdout-path") && !n.has("linux,stdout-path"))
    }

    /// The explicit console, or serial0 only when neither console property exists, and its colon options.
    pub fn stdout(&self) -> Option<(Node<'a>, &'a [u8])> {
        if self.stdout_uses_serial0() { return Some((self.resolve(b"serial0")?, b"")); }
        let chosen = self.at_path(b"/chosen")?;
        let path = if chosen.has("stdout-path") { chosen.string("stdout-path")? } else { chosen.string("linux,stdout-path")? };
        let (name, options) = match path.iter().position(|&b| b == b':') { Some(i) => (&path[..i], &path[i + 1..]), None => (path, &path[path.len()..]) };
        Some((self.resolve(name)?, options))
    }

    /// The memory reservation block's entries (address, size), at most 64 unless opened with open_checked.
    pub fn reservations(&self) -> impl Iterator<Item = (u64, u64)> + 'a {
        let block = self.reservations;
        (0..block.len() / 16).map_while(move |i| { let (a, s) = (be64(block, i * 16)?, be64(block, i * 16 + 8)?); (a != 0 || s != 0).then_some((a, s)) })
    }
}

/// A node of the tree: where its token is, its depth, and its ancestors' tokens (the root's first).
#[derive(Clone, Copy)]
pub struct Node<'a> { tree: Tree<'a>, at: usize, depth: usize, up: [usize; MAX_DEPTH] }

pub struct Props<'a> { tree: Tree<'a>, at: usize }
impl<'a> Iterator for Props<'a> {
    type Item = (&'a [u8], &'a [u8]);
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let (token, next) = self.tree.token(self.at)?;
            self.at = next;
            match token { Token::Prop(name, value) => return Some((name, value)), Token::Nop => {} _ => { self.at = usize::MAX; return None; } }
        }
    }
}

/// The addresses and sizes of a `reg`, translated to the CPU's addresses through the ancestors' `ranges`.
pub struct Regs<'a> { node: Node<'a>, value: &'a [u8], address: u32, size: u32, at: usize }
impl<'a> Iterator for Regs<'a> {
    type Item = (u64, u64);
    fn next(&mut self) -> Option<(u64, u64)> {
        let step = 4 * (self.address + self.size) as usize;
        if step == 0 || self.at + step > self.value.len() { return None; }
        let address = cells_at(self.value, self.at, self.address)?;
        let size = cells_at(self.value, self.at + 4 * self.address as usize, self.size)?;
        self.at += step;
        Some((self.node.translate(address)?, size))
    }
}

impl<'a> Node<'a> {
    fn at_token(tree: Tree<'a>, at: usize, depth: usize, up: [usize; MAX_DEPTH]) -> Node<'a> { Node { tree, at, depth, up } }
    /// Its name with the unit address ("serial@1c28000"); the root's is empty.
    pub fn name(&self) -> &'a [u8] { match self.tree.token(self.at) { Some((Token::Begin(name), _)) => name, _ => b"" } }
    fn named(&self, part: &[u8]) -> bool {
        let name = self.name();
        name == part || (!part.contains(&b'@') && name.split(|&b| b == b'@').next() == Some(part))
    }
    pub fn depth(&self) -> usize { self.depth }
    /// Its ancestor at `depth` (0 the root), or itself at its own depth.
    pub fn ancestor(&self, depth: usize) -> Option<Node<'a>> {
        if depth == self.depth { return Some(*self); }
        (depth < self.depth).then(|| Node::at_token(self.tree, self.up[depth], depth, self.up))
    }
    pub fn parent(&self) -> Option<Node<'a>> { self.depth.checked_sub(1).and_then(|d| self.ancestor(d)) }
    pub fn is_child_of(&self, other: &Node<'a>) -> bool { self.depth == other.depth + 1 && self.up[other.depth] == other.at }

    pub fn props(&self) -> Props<'a> {
        let at = match self.tree.token(self.at) { Some((Token::Begin(_), next)) => next, _ => usize::MAX };
        Props { tree: self.tree, at }
    }
    pub fn prop(&self, name: &str) -> Option<&'a [u8]> { self.props().find(|(n, _)| *n == name.as_bytes()).map(|(_, v)| v) }
    pub fn has(&self, name: &str) -> bool { self.prop(name).is_some() }
    pub fn u32(&self, name: &str) -> Option<u32> { self.prop(name).filter(|v| v.len() == 4).and_then(|v| be32(v, 0)) }
    /// A string property, without its NUL; None when it has none.
    pub fn string(&self, name: &str) -> Option<&'a [u8]> { let v = self.prop(name)?; Some(&v[..v.iter().position(|&b| b == 0)?]) }
    /// Whether one of its `compatible` strings is in `any`.
    pub fn compatible(&self, any: &[&str]) -> bool {
        self.prop("compatible").is_some_and(|v| v.split(|&b| b == 0).any(|c| any.iter().any(|a| a.as_bytes() == c)))
    }
    /// `status` absent, "okay" or "ok".
    pub fn enabled(&self) -> bool { self.string("status").map_or(true, |s| s == b"okay" || s == b"ok") }

    /// Its own `#address-cells` and `#size-cells` (2 and 1 when absent): how its children's `reg` reads.
    pub fn cells(&self) -> (u32, u32) { (self.u32("#address-cells").unwrap_or(2), self.u32("#size-cells").unwrap_or(1)) }

    /// Its `reg`, in its parent's cells; None without one, or with cells this reader does not take (more than two).
    pub fn reg(&self) -> Option<Regs<'a>> {
        let (address, size) = self.parent()?.cells();
        if address == 0 || address > 2 || size > 2 { return None; }
        Some(Regs { node: *self, value: self.prop("reg")?, address, size, at: 0 })
    }
    /// The first address and size of its `reg`.
    pub fn first_reg(&self) -> Option<(u64, u64)> { self.reg()?.next() }

    // `address`, in its parent's space, as the CPU sees it: through each ancestor's `ranges` up to the root. An ancestor
    // without `ranges` maps nothing (None); an empty one maps one to one.
    fn translate(&self, mut address: u64) -> Option<u64> {
        for depth in (1..self.depth).rev() {
            let bus = self.ancestor(depth)?;
            let ranges = bus.prop("ranges")?;
            if ranges.is_empty() { continue; }
            let ((child, size), parent) = (bus.cells(), self.ancestor(depth - 1)?.cells().0);
            if child == 0 || child > 2 || parent == 0 || parent > 2 || size == 0 || size > 2 { return None; }
            let entry = 4 * (child + parent + size) as usize;
            let mut found = None;
            for at in (0..ranges.len() / entry).map(|i| i * entry) {
                let (from, to, len) = (cells_at(ranges, at, child)?, cells_at(ranges, at + 4 * child as usize, parent)?, cells_at(ranges, at + 4 * (child + parent) as usize, size)?);
                if address >= from && address - from < len { found = Some(to.checked_add(address - from)?); break; }
            }
            address = found?;
        }
        Some(address)
    }

    /// The `interrupt-parent` it has or inherits.
    pub fn interrupt_parent(&self) -> Option<u32> { (0..=self.depth).rev().find_map(|d| self.ancestor(d)?.u32("interrupt-parent")) }
}

// The board.

/// How the console's registers are reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UartKind {
    /// Arm's PL011, or the SBSA generic UART (its subset).
    Pl011,
    /// A 16550: register `n` at `n << shift`, accessed `width` bytes wide; `designware` for Synopsys's DW APB UART
    /// (the A64's), whose busy-detect interrupt asks for its status register to be read.
    Ns16550 { shift: u8, width: u8, designware: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Uart {
    pub base: u64,
    pub kind: UartKind,
    /// Its SPI (the interrupt line less 32), when its interrupt goes to the GIC.
    pub spi: Option<u32>,
    /// The speed in `stdout-path`'s options, else `current-speed`.
    pub speed: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gic {
    /// 2 (GIC-400 and its kind: the CPU interface in memory) or 3.
    pub version: u8,
    pub distributor: u64,
    /// GICv2: the CPU interface; 0 on GICv3.
    pub cpu_interface: u64,
    /// GICv3: the first redistributor; 0 on GICv2.
    pub redistributor: u64,
    /// GICv3's ITS, GICv2's v2m MSI frame; 0 when there is none.
    pub its: u64,
    pub v2m: u64,
    phandle: Option<u32>,
}

/// A counter erratum a timer node names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Erratum {
    /// `allwinner,erratum-unknown1`, the A64's: a read can be wrong, its low bits all ones or all zeros.
    Sun50iA64,
    /// `fsl,erratum-a008585`, Freescale's: a read can be wrong, until two reads agree.
    FslA008585,
}

/// PSCI's conduit, from `/psci`'s `method`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conduit { Smc, Hvc }

/// A framebuffer the firmware left on (`simple-framebuffer`): 32-bit pixels only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Framebuffer { pub base: u64, pub size: u64, pub width: u32, pub height: u32, pub stride: u32, pub bgr: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchdogKind { A31, V103 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watchdog { pub base: u64, pub kind: WatchdogKind }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Board {
    pub gic: Option<Gic>,
    /// The EL1 virtual timer's interrupt ID (a PPI: 16 + its number), from `arm,armv8-timer`'s third interrupt.
    pub timer: Option<u32>,
    /// A known erratum of the counter its timer node names.
    pub timer_erratum: Option<Erratum>,
    pub psci: Option<Conduit>,
    pub console: Option<Uart>,
    /// A PL031 real-time clock and its SPI.
    pub rtc: Option<(u64, Option<u32>)>,
    /// A generic ECAM PCI host: its base and its first and last bus.
    pub ecam: Option<(u64, u8, u8)>,
    pub framebuffer: Option<Framebuffer>,
    /// A supported Allwinner watchdog and its register layout (205-KRN-0340).
    pub watchdog: Option<Watchdog>,
    /// The board's status LED on an Allwinner pin controller, blinked with the boot CPU's tick (100004-PRT-0019).
    pub status_led: Option<Led>,
    /// Whether any node is `dma-coherent`: none on the Allwinner boards, whose DMA bypasses the caches (100004-KRN-0304).
    pub dma_coherent: bool,
    /// The H5's UART1, a second console channel the kernel opens (100004-KRN-0378).
    pub second_uart: Option<SecondUart>,
}

/// A second 16550 the kernel drives as a console channel: its base, SPI, and the CCU and pin controller it opens through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SecondUart { pub base: u64, pub spi: u32, pub ccu: u64, pub pio: u64 }

// The H5's CCU, pin controller and UART1 (the AP6212A's Bluetooth line, PG6 to PG9).
pub const H5_CCU: u64 = 0x01C2_0000;
pub const H5_PIO: u64 = 0x01C2_0800;
pub const H5_UART1: u64 = 0x01C2_8400;

/// The H5's UART1 on its exact tuple alone (100004-KRN-0378): the root `allwinner,sun50i-h5`, the H5's CCU and pin
/// controller enabled at their addresses, and the node at 0x01C28400 enabled as a DesignWare 16550 with 32-bit registers
/// 4 bytes apart on SPI 1.
pub fn h5_second_uart(tree: &Tree) -> Option<SecondUart> { h5_second_uart_with(tree, gic(tree).as_ref()) }

fn h5_second_uart_with(tree: &Tree, gic: Option<&Gic>) -> Option<SecondUart> {
    let at = |kind: &str, base: u64| tree.find(|n| n.enabled() && n.compatible(&[kind]) && n.first_reg().is_some_and(|(a, s)| a == base && s >= 0x400)).is_some();
    if !tree.at_path(b"/")?.compatible(&["allwinner,sun50i-h5"]) || !at("allwinner,sun50i-h5-ccu", H5_CCU) || !at("allwinner,sun50i-h5-pinctrl", H5_PIO) { return None; }
    let uart = tree.find(|n| n.compatible(&["snps,dw-apb-uart"]) && n.first_reg().is_some_and(|(a, _)| a == H5_UART1))?;
    let enabled = (0..=uart.depth).all(|d| uart.ancestor(d).is_some_and(|n| n.enabled()));
    (enabled && uart.u32("reg-shift") == Some(2) && uart.u32("reg-io-width") == Some(4) && spi(&uart, gic) == Some(1))
        .then_some(SecondUart { base: H5_UART1, spi: 1, ccu: H5_CCU, pio: H5_PIO })
}

/// A pin of an Allwinner pin controller: its port's registers (configuration, then data at 0x10) and the pin's number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Led { pub port: u64, pub pin: u8 }

// The Allwinner pin controllers whose ports are 0x24 bytes apart, each port's data register at 0x10 of it.
const SUNXI_PINS: [&str; 9] = ["allwinner,sun50i-h616-pinctrl", "allwinner,sun50i-h616-r-pinctrl", "allwinner,sun50i-h6-pinctrl",
    "allwinner,sun50i-h6-r-pinctrl", "allwinner,sun50i-h5-pinctrl", "allwinner,sun50i-a64-pinctrl", "allwinner,sun50i-a64-r-pinctrl",
    "allwinner,sun8i-h3-pinctrl", "allwinner,sun8i-h3-r-pinctrl"];

/// The `gpio-leds` child that shows the board's state: `function` "status" or "heartbeat", a "heartbeat" trigger, or a
/// `label` ending ":status" (older trees); only on a pin controller of SUNXI_PINS, and within its registers.
pub fn status_led(tree: &Tree) -> Option<Led> {
    let leds = enabled_compatible(tree, &["gpio-leds"])?;
    let led = tree.find(|n| n.is_child_of(&leds) && n.enabled() && (matches!(n.string("function"), Some(b"status" | b"heartbeat"))
        || n.string("linux,default-trigger") == Some(b"heartbeat") || n.string("label").is_some_and(|l| l.ends_with(b":status"))))?;
    let gpios = led.prop("gpios")?;
    let pins = tree.by_phandle(be32(gpios, 0)?).filter(|n| n.enabled() && n.compatible(&SUNXI_PINS) && n.u32("#gpio-cells") == Some(3))?;
    let (bank, pin, (base, size)) = (be32(gpios, 4)?, be32(gpios, 8)?, pins.first_reg()?);
    let port = base.checked_add(bank as u64 * 0x24)?;
    (bank < 16 && pin < 32 && port + 0x24 <= base.saturating_add(size)).then_some(Led { port, pin: pin as u8 })
}

const GIC_V2: [&str; 4] = ["arm,gic-400", "arm,cortex-a15-gic", "arm,cortex-a7-gic", "arm,cortex-a9-gic"];

fn enabled_compatible<'a>(tree: &Tree<'a>, any: &[&str]) -> Option<Node<'a>> { tree.find(|n| n.enabled() && n.compatible(any)) }

/// The interrupt controller: the first enabled GIC of a kind this reader knows.
pub fn gic(tree: &Tree) -> Option<Gic> {
    let node = tree.find(|n| n.enabled() && n.has("interrupt-controller") && (n.compatible(&["arm,gic-v3"]) || n.compatible(&GIC_V2)))?;
    let mut reg = node.reg()?;
    let phandle = node.u32("phandle").or_else(|| node.u32("linux,phandle"));
    let child = |kind: &str| tree.find(|n| n.is_child_of(&node) && n.enabled() && n.compatible(&[kind])).and_then(|n| n.first_reg()).map_or(0, |(a, _)| a);
    if node.compatible(&["arm,gic-v3"]) {
        let (distributor, redistributor) = (reg.next()?.0, reg.next()?.0);
        Some(Gic { version: 3, distributor, cpu_interface: 0, redistributor, its: child("arm,gic-v3-its"), v2m: 0, phandle })
    } else {
        let (distributor, cpu_interface) = (reg.next()?.0, reg.next()?.0);
        Some(Gic { version: 2, distributor, cpu_interface, redistributor: 0, its: 0, v2m: child("arm,gic-v2m-frame"), phandle })
    }
}

// Interrupt `index` of `node` when it goes to `gic` (three cells: kind, number, flags): (kind, number).
fn interrupt(node: &Node, gic: &Gic, index: usize) -> Option<(u32, u32)> {
    let parent = node.interrupt_parent()?;
    let gic_parent = gic.phandle?;
    let forwarded = parent != gic_parent;
    if forwarded {
        let bridge = node.tree.by_phandle(parent)?;
        if !(0..=bridge.depth).all(|d| bridge.ancestor(d).is_some_and(|n| n.enabled())) || !bridge.has("interrupt-controller") || bridge.u32("#interrupt-cells") != Some(3)
            || !bridge.compatible(&["allwinner,sunxi-wakeupgen"]) || bridge.interrupt_parent() != Some(gic_parent) { return None; }
    }
    let value = node.prop("interrupts")?;
    let at = index.checked_mul(12)?;
    let spec = (be32(value, at)?, be32(value, at.checked_add(4)?)?);
    be32(value, at.checked_add(8)?)?;
    if forwarded && spec.0 != 0 { return None; }
    Some(spec)
}
fn spi(node: &Node, gic: Option<&Gic>) -> Option<u32> { interrupt(node, gic?, 0).filter(|&(kind, _)| kind == 0).map(|(_, n)| n) }

fn decimal(text: &[u8]) -> Option<u32> {
    let digits = text.iter().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 || digits > 9 { return None; }
    text[..digits].iter().try_fold(0u32, |n, &d| n.checked_mul(10)?.checked_add((d - b'0') as u32))
}

/// The console `stdout-path` names, if it is a UART this reader knows, enabled, with an address.
pub fn console(tree: &Tree) -> Option<Uart> { console_with(tree, gic(tree).as_ref()) }

fn console_with(tree: &Tree, gic: Option<&Gic>) -> Option<Uart> {
    let (node, options) = tree.stdout()?;
    if !(0..=node.depth).all(|d| node.ancestor(d).is_some_and(|n| n.enabled())) { return None; }
    let sunxi = node.compatible(&["allwinner,uart-v100"]);
    let kind = if node.compatible(&["arm,pl011", "arm,sbsa-uart"]) { UartKind::Pl011 } else if node.compatible(&["snps,dw-apb-uart", "ns16550a", "ns16550", "ns16450", "allwinner,uart-v100"]) {
        let shift = if node.has("reg-shift") { node.u32("reg-shift")? } else if sunxi { 2 } else { 0 };
        let width = if node.has("reg-io-width") { node.u32("reg-io-width")? } else if sunxi { 4 } else { 1 };
        if shift > 3 || !matches!(width, 1 | 2 | 4) || (sunxi && (shift != 2 || width != 4)) { return None; }
        UartKind::Ns16550 { shift: shift as u8, width: width as u8, designware: sunxi || node.compatible(&["snps,dw-apb-uart"]) }
    } else { return None };
    let (base, _) = node.first_reg()?;
    if base == 0 { return None; }
    Some(Uart { base, kind, spi: spi(&node, gic), speed: decimal(options).or_else(|| node.u32("current-speed")) })
}

/// What every board has, from the tree.
pub fn board(tree: &Tree) -> Board {
    let gic = gic(tree);
    let timer_node = enabled_compatible(tree, &["arm,armv8-timer"]);
    // The third of the timer's four interrupts is the EL1 virtual timer's, a PPI (kind 1).
    let timer = timer_node.zip(gic.as_ref()).and_then(|(n, g)| interrupt(&n, g, 2)).filter(|&(kind, n)| kind == 1 && n < 16).map(|(_, n)| 16 + n);
    let timer_erratum = timer_node.and_then(|n| if n.has("allwinner,erratum-unknown1") { Some(Erratum::Sun50iA64) } else if n.has("fsl,erratum-a008585") { Some(Erratum::FslA008585) } else { None });
    let psci = enabled_compatible(tree, &["arm,psci-1.0", "arm,psci-0.2"]).and_then(|n| match n.string("method") {
        Some(b"smc") => Some(Conduit::Smc), Some(b"hvc") => Some(Conduit::Hvc), _ => None,
    });
    let rtc = enabled_compatible(tree, &["arm,pl031"]).and_then(|n| Some((n.first_reg()?.0, spi(&n, gic.as_ref()))));
    let ecam = enabled_compatible(tree, &["pci-host-ecam-generic"]).and_then(|n| {
        let (base, size) = n.first_reg()?;
        let range = n.prop("bus-range");
        let (first, last) = match range { Some(r) if r.len() == 8 => (be32(r, 0)?, be32(r, 4)?), None => (0, 255), _ => return None };
        (first <= last && last <= 255 && ((last - first + 1) as u64) << 20 <= size).then_some((base, first as u8, last as u8))
    });
    let framebuffer = enabled_compatible(tree, &["simple-framebuffer"]).and_then(|n| {
        let (base, size) = n.first_reg()?;
        let (width, height, stride) = (n.u32("width")?, n.u32("height")?, n.u32("stride")?);
        let bgr = match n.string("format")? { b"a8r8g8b8" | b"x8r8g8b8" => true, b"a8b8g8r8" | b"x8b8g8r8" => false, _ => return None };
        (width > 0 && height > 0 && stride as u64 >= 4 * width as u64 && size >= stride as u64 * height as u64).then_some(Framebuffer { base, size, width, height, stride, bgr })
    });
    let watchdog = enabled_compatible(tree, &["allwinner,sun6i-a31-wdt", "allwinner,wdt-v103"]).and_then(|n| {
        let (base, size) = n.first_reg()?;
        let kind = if n.compatible(&["allwinner,wdt-v103"]) { WatchdogKind::V103 } else { WatchdogKind::A31 };
        (base != 0 && size >= 0x20).then_some(Watchdog { base, kind })
    });
    let dma_coherent = tree.find(|n| n.has("dma-coherent")).is_some();
    let second_uart = h5_second_uart_with(tree, gic.as_ref());
    Board { console: console_with(tree, gic.as_ref()), gic, timer, timer_erratum, psci, rtc, ecam, framebuffer, watchdog, status_led: status_led(tree), dma_coherent, second_uart }
}

/// Calls `each` with the MPIDR (`reg`) of every enabled CPU of `/cpus` that PSCI starts, in the tree's order;
/// the count of those and of the CPUs it leaves out (another `enable-method`, or a `reg` this reader cannot take).
pub fn cpus(tree: &Tree, mut each: impl FnMut(u64)) -> (usize, usize) {
    let (mut started, mut left) = (0, 0);
    let Some(parent) = tree.at_path(b"/cpus") else { return (0, 0) };
    let address = parent.cells().0;
    tree.walk(|n| {
        if n.is_child_of(&parent) && n.string("device_type") == Some(b"cpu") && n.enabled() {
            let mpidr = n.prop("reg").filter(|r| r.len() >= 4 * address as usize).and_then(|r| cells_at(r, 0, address));
            match (mpidr, n.string("enable-method")) {
                (Some(m), Some(b"psci")) => { each(m); started += 1; }
                _ => left += 1,
            }
        }
        true
    });
    (started, left)
}

/// Calls `each` with every reserved range: the memory reservation block's, then `/reserved-memory`'s children's.
pub fn reserved(tree: &Tree, mut each: impl FnMut(u64, u64)) {
    for (address, size) in tree.reservations() { each(address, size); }
    let Some(parent) = tree.at_path(b"/reserved-memory") else { return };
    tree.walk(|n| { if n.is_child_of(&parent) && n.enabled() { if let Some(reg) = n.reg() { for (a, s) in reg { each(a, s); } } } true });
}

/// The single reserved MIND-LOG 1 range, before any write (100005-KRN-0374). All intervals are half-open.
/// The caller checks the firmware map, including the memory type of each identity-map block.
pub fn log_range(tree: &Tree, window: u64, image: (u64, u64), memory: impl FnOnce(u64, u64) -> Result<(), &'static str>)
    -> Result<Option<(u64, u64)>, &'static str> {
    let mut found = None;
    let mut duplicate = false;
    let complete = tree.walk(|n| {
        if n.depth == 2 && n.compatible(&["mind,log"]) && n.enabled()
            && n.parent().is_some_and(|p| p.name() == b"reserved-memory" && p.enabled()) {
            duplicate |= found.replace(*n).is_some();
        }
        true
    });
    let Some(log) = found else { return Ok(None) };
    if !complete { return Err("INCOMPLETE TREE"); }
    if duplicate { return Err("MULTIPLE LOG RANGES"); }
    if log.prop("no-map") != Some(&[]) || log.has("reusable") { return Err("NEEDS NO-MAP"); }
    if log.parent().and_then(|p| p.prop("ranges")) != Some(&[]) || log.props().filter(|p| p.0 == b"reg").count() != 1 {
        return Err("BAD LOG RANGE");
    }
    let mut reg = log.reg().ok_or("BAD LOG RANGE")?;
    if reg.size == 0 || reg.value.len() != 4 * (reg.address + reg.size) as usize { return Err("BAD LOG RANGE"); }
    let (start, size) = reg.next().ok_or("BAD LOG RANGE")?;
    if (start | size) & 4095 != 0 { return Err("UNALIGNED RANGE"); }
    if !(65536..=16 << 20).contains(&size) { return Err("BAD LOG SIZE"); }
    let end = start.checked_add(size).filter(|&e| start != 0 && e <= window).ok_or("OUTSIDE MAP")?;
    if image.0 < end && start < image.1 { return Err("KERNEL IMAGE"); }
    memory(start, end)?;
    let mut conflict = false;
    tree.walk(|n| {
        if n.at == log.at || n.string("device_type") == Some(b"memory") || !n.has("reg") { return true; }
        // Only CPU-visible registers have an address translation through every bus on the path.
        if (1..n.depth).any(|d| n.ancestor(d).is_some_and(|a| !a.has("ranges"))) { return true; }
        let Some(mut regs) = n.reg() else { conflict = true; return false };
        if regs.size == 0 { return true; }
        let step = 4 * (regs.address + regs.size) as usize;
        conflict = regs.value.len() % step != 0 || (0..regs.value.len() / step).any(|_| {
            regs.next().is_none_or(|(a, s)| s != 0 && a.checked_add(s).is_none_or(|e| a < end && e > start))
        });
        !conflict
    });
    if conflict { return Err("REGISTER OR RESERVATION"); }
    Ok(Some((start, size)))
}

/// AArch64 maps an entire 2 MiB block as cacheable if any of it is RAM (arch/aarch64/mmu.rs).
pub fn log_memory(start: u64, end: u64, map: impl Iterator<Item = (u32, u64, u64)>,
    ram: impl Fn(u32) -> bool) -> Result<(), &'static str> {
    let mask = (1 << 21) - 1;
    let mut reserved = false;
    for (kind, at, pages) in map {
        let last = pages.checked_mul(4096).and_then(|s| at.checked_add(s)).ok_or("BAD MEMORY MAP")?;
        if pages == 0 { continue; }
        if kind == 0 && at <= start && last >= end { reserved = true; }
        if kind != 0 && at < end && last > start { return Err("NOT RESERVED"); }
        if ram(kind) && (at & !mask) < end && last > (start & !mask) { return Err("CACHEABLE BLOCK"); }
    }
    if reserved { Ok(()) } else { Err("NOT RESERVED") }
}

/// A device node the kernel may lend (100000-KRN-0171): enabled with its ancestors, with a compatible string and every
/// `reg` range on the CPU's bus; not memory, `/reserved-memory`'s, the GIC and what it holds, nor a generic ECAM host,
/// which the kernel drives. Its first DEVICE_MAX ranges and SPIs; `more` when it has others.
pub const DEVICE_MAX: usize = 8;
pub struct Device<'a> {
    pub compatible: &'a [u8],
    pub regs: [(u64, u64); DEVICE_MAX],
    pub reg_count: usize,
    /// Its interrupts that go to the GIC as SPIs, by number (line n is interrupt 32 + n).
    pub lines: [u32; DEVICE_MAX],
    pub line_count: usize,
    pub more: bool,
    /// The console `stdout-path` names.
    pub console: bool,
}

/// Calls `each` with every device node, in the tree's order.
pub fn devices(tree: &Tree, mut each: impl FnMut(&Device)) {
    let gic_node = tree.find(|n| n.enabled() && n.has("interrupt-controller") && (n.compatible(&["arm,gic-v3"]) || n.compatible(&GIC_V2)));
    let gic = gic(tree);
    let console = tree.stdout().map(|(n, _)| n.at);
    let reserved = tree.at_path(b"/reserved-memory");
    tree.walk(|n| {
        if n.depth == 0 { return true; }
        let within = |other: &Option<Node>| other.as_ref().is_some_and(|o| n.at == o.at || (o.depth < n.depth && n.up[o.depth] == o.at));
        let kernels = within(&gic_node) || within(&reserved) || (1..=n.depth).any(|d| n.ancestor(d).is_some_and(|a| a.compatible(&["pci-host-ecam-generic"])));
        if kernels || n.string("device_type") == Some(b"memory") || !(1..=n.depth).all(|d| n.ancestor(d).is_some_and(|a| a.enabled())) { return true; }
        let Some(compatible) = n.prop("compatible").and_then(|v| v.split(|&b| b == 0).next()).filter(|c| !c.is_empty()) else { return true };
        let Some(reg) = n.reg() else { return true };
        let step = 4 * (reg.address + reg.size) as usize;
        let total = if step == 0 { 0 } else { reg.value.len() / step };
        let mut device = Device { compatible, regs: [(0, 0); DEVICE_MAX], reg_count: 0, lines: [0; DEVICE_MAX], line_count: 0, more: false, console: console == Some(n.at) };
        let mut translated = 0;
        for range in reg {
            if translated < DEVICE_MAX { device.regs[translated] = range; } else { device.more = true; }
            translated += 1;
        }
        // A range that does not reach the CPU's bus (behind an I2C or SPI controller, a bus without `ranges`): not ours.
        if total == 0 || translated != total { return true; }
        device.reg_count = translated.min(DEVICE_MAX);
        if let Some(g) = gic.as_ref() {
            for index in 0..n.prop("interrupts").map_or(0, |v| v.len() / 12) {
                let Some((0, number)) = interrupt(n, g, index) else { continue };
                if device.line_count < DEVICE_MAX { device.lines[device.line_count] = number; device.line_count += 1; } else { device.more = true; }
            }
        }
        each(&device);
        true
    });
}
