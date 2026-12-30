//! The Orange Pi 4 Pro's analogue audio (205-KRN-0399): the exact tuple the pages are lent on, and init's masked writes.
#![allow(dead_code)]
#[path = "../common/abi.rs"]
mod abi;
#[path = "../common/fdt.rs"]
mod fdt;
#[path = "../common/nodes.rs"]
mod nodes;
#[path = "../common/a733_mmc.rs"]
mod a733_mmc;
#[path = "../common/a733_audio.rs"]
mod audio;
use audio::{Binding, Block, Fault};
use std::collections::BTreeMap;

#[derive(Clone)]
enum V { C(Vec<u32>), T(&'static str) }
type Tree = Vec<(usize, &'static str, Vec<(&'static str, V)>)>;
fn c(v: &[u32]) -> V { V::C(v.to_vec()) }
use V::T;

/// The board's nodes this binding reads, as in its live tree; handles are the test's own.
fn board() -> Tree {
    let group = |handle, function, pins, drive, pull| vec![("phandle", c(&[handle])), ("function", T(function)), ("pins", T(pins)), ("drive-strength", c(&[drive])), (pull, c(&[]))];
    let ten: Vec<u32> = (0..10).flat_map(|i| [0, 69 + 2 * i, 4]).collect();
    vec![
        (0, "", vec![("compatible", T("xunlong,orangepi-4-pro\0arm,sun60iw2p1")), ("#address-cells", c(&[2])), ("#size-cells", c(&[2])), ("interrupt-parent", c(&[1]))]),
        (1, "interrupt-controller@3400000", vec![("compatible", T("arm,gic-v3")), ("phandle", c(&[1])), ("interrupt-controller", c(&[])), ("#interrupt-cells", c(&[3])), ("reg", c(&[0, 0x340_0000, 0, 0x1_0000]))]),
        (1, "soc@3000000", vec![("#address-cells", c(&[2])), ("#size-cells", c(&[2])), ("ranges", c(&[]))]),
        (2, "ccu@2002000", vec![("compatible", T("allwinner,sun60iw2-ccu")), ("reg", c(&[0, 0x200_2000, 0, 0x2000])), ("phandle", c(&[2])), ("#clock-cells", c(&[1])), ("#reset-cells", c(&[1]))]),
        (2, "pinctrl@2000000", vec![("compatible", T("allwinner,sun60iw2-pinctrl")), ("reg", c(&[0, 0x200_0000, 0, 0x600])), ("interrupts", V::C(ten))]),
        (3, "twi7@0", group(10, "twi7", "PJ22\0PJ23", 10, "bias-pull-up")),
        (3, "i2s4@0", group(11, "i2s4_mclk", "PK1", 20, "bias-disable")),
        (3, "i2s4@1", group(12, "i2s4_bclk", "PK0", 20, "bias-disable")),
        (3, "i2s4@2", group(13, "i2s4_lrck", "PK2", 20, "bias-disable")),
        (3, "i2s4@3", group(14, "i2s4_dout0", "PK4", 20, "bias-disable")),
        (3, "i2s4@4", group(15, "i2s4_din0", "PK3", 20, "bias-disable")),
        (2, "dma-controller@4601000", vec![("compatible", T("allwinner,dma-v106")), ("reg", c(&[0, 0x460_1000, 0, 0x2000])), ("phandle", c(&[3])), ("clocks", c(&[2, 0x62, 2, 0x61])), ("resets", c(&[2, 0x0B])), ("dma-channels", c(&[16]))]),
        (2, "twi@2517000", vec![("compatible", T("allwinner,sunxi-twi-v101")), ("reg", c(&[0, 0x251_7000, 0, 0x400])), ("status", T("okay")), ("#address-cells", c(&[1])), ("#size-cells", c(&[0])),
            ("clocks", c(&[2, 0xA8])), ("resets", c(&[2, 0x37])), ("clock-frequency", c(&[400_000])), ("twi_drv_used", c(&[1])), ("pinctrl-0", c(&[10]))]),
        (3, "es8388@10", vec![("compatible", T("everest,es8388\0everest,es8389")), ("reg", c(&[0x10])), ("status", T("okay")), ("phandle", c(&[4]))]),
        (2, "i2s4_plat@2536000", vec![("compatible", T("allwinner,sunxi-snd-plat-i2s")), ("reg", c(&[0, 0x253_6000, 0, 0xA0])), ("status", T("okay")), ("phandle", c(&[5])),
            ("clocks", c(&[2, 0x23, 2, 0x25, 2, 0x26, 2, 0x09, 2, 0xD0, 2, 0xCF])), ("resets", c(&[2, 0x4E])), ("dmas", c(&[3, 7, 3, 7])), ("tx-fifo-size", c(&[128])), ("rx-fifo-size", c(&[128])),
            ("tx-pin", c(&[0])), ("rx-pin", c(&[0])), ("pinctrl-0", c(&[11, 12, 13, 14, 15]))]),
        (2, "i2s4_mach", vec![("status", T("okay")), ("soundcard-mach,format", T("i2s")), ("soundcard-mach,slot-num", c(&[2])), ("soundcard-mach,slot-width", c(&[32])), ("soundcard-mach,bitclock-master", c(&[6])), ("soundcard-mach,frame-master", c(&[6]))]),
        (3, "soundcard-mach,cpu", vec![("sound-dai", c(&[5])), ("phandle", c(&[6]))]),
        (3, "soundcard-mach,codec", vec![("sound-dai", c(&[4]))]),
    ]
}

fn blob(tree: &Tree) -> Vec<u8> {
    let (mut body, mut names) = (Vec::new(), Vec::new());
    let word = |out: &mut Vec<u8>, w: u32| out.extend_from_slice(&w.to_be_bytes());
    let pad = |out: &mut Vec<u8>| while out.len() % 4 != 0 { out.push(0) };
    let mut open = 0;
    for (depth, name, props) in tree {
        while open > *depth { word(&mut body, 2); open -= 1; }
        word(&mut body, 1);
        body.extend_from_slice(name.as_bytes());
        body.push(0);
        pad(&mut body);
        open += 1;
        for (key, value) in props {
            let raw: Vec<u8> = match value { V::C(v) => v.iter().flat_map(|w| w.to_be_bytes()).collect(), T(t) => [t.as_bytes(), &[0]].concat() };
            word(&mut body, 3);
            word(&mut body, raw.len() as u32);
            word(&mut body, names.len() as u32);
            names.extend_from_slice(key.as_bytes());
            names.push(0);
            body.extend_from_slice(&raw);
            pad(&mut body);
        }
    }
    for _ in 0..open { word(&mut body, 2); }
    word(&mut body, 9);
    let mut out = Vec::new();
    for w in [0xD00D_FEED, (56 + body.len() + names.len()) as u32, 56, (56 + body.len()) as u32, 40, 17, 16, 0, names.len() as u32, body.len() as u32] { word(&mut out, w); }
    out.extend_from_slice(&[0; 16]);
    out.extend_from_slice(&body);
    out.extend_from_slice(&names);
    out
}

fn table(tree: &fdt::Tree) -> nodes::Nodes {
    let mut t = nodes::Nodes::new();
    fdt::devices(tree, |d| { t.add(d.compatible, if d.more { abi::NODE_MORE } else { 0 }, &d.regs[..d.reg_count], &d.lines[..d.line_count]); });
    t
}
fn check(tree: &Tree) -> Result<Option<Binding>, &'static str> {
    let data = blob(tree);
    let tree = fdt::Tree::open(&data).unwrap();
    audio::find(&tree, table(&tree).as_bytes())
}
fn prop<'a>(tree: &'a mut Tree, node: &str, key: &str) -> &'a mut V {
    &mut tree.iter_mut().find(|n| n.1 == node).unwrap().2.iter_mut().find(|p| p.0 == key).unwrap().1
}

#[test]
fn the_board_is_found_and_another_board_has_no_such_audio() {
    let b = check(&board()).unwrap().unwrap();
    assert_eq!(b, Binding { ccu: 0, pins: 1, dma: 2, bus: 3, i2s: 4 });
    let (mut bus, mut args) = (String::new(), String::new());
    b.bus_args(&mut bus).unwrap();
    b.args(&mut args).unwrap();
    assert_eq!((bus.as_str(), args.as_str()), ("allwinner,sunxi-twi-v101 reg=0x2517000", "allwinner,sunxi-snd-plat-i2s reg=0x2536000"));
    for root in ["xunlong,orangepi-4-pro", "arm,sun60iw2p1", "xunlong,orangepi-zero3\0allwinner,sun50i-h618"] {
        let mut t = board();
        *prop(&mut t, "", "compatible") = T(root);
        assert_eq!(check(&t), Ok(None), "{root:?}");
    }
}

/// Every property the binding reads: changed or taken away, nothing is lent.
#[test]
fn any_other_description_is_refused() {
    let whole = board();
    // Not the binding's: the root and the bus of all (below), and the pins' interrupts, which nobody is lent here.
    let unread = |node: &str, key: &str| matches!((node, key), ("" | "soc@3000000" | "interrupt-controller@3400000", _) | (_, "interrupts"));
    for (at, (_, node, props)) in whole.iter().enumerate() {
        for (k, (key, value)) in props.iter().enumerate() {
            if unread(node, key) { continue; }
            let mut gone = whole.clone();
            gone[at].2.remove(k);
            assert!(check(&gone).is_err(), "{node} without {key}");
            let mut other = whole.clone();
            match value {
                // An empty property is only there or not.
                V::C(v) if v.is_empty() => continue,
                V::C(v) => for i in 0..v.len() {
                    let mut v = v.clone();
                    v[i] ^= 0x40;
                    other[at].2[k].1 = V::C(v);
                    assert!(check(&other).is_err(), "{node}'s {key}, cell {i}");
                },
                T(_) => { other[at].2[k].1 = T("other"); assert!(check(&other).is_err(), "{node}'s {key}"); }
            }
        }
        if at >= 3 {
            let mut gone = whole.clone();
            let depth = gone[at].0;
            gone.remove(at);
            while gone.get(at).is_some_and(|n| n.0 > depth) { gone.remove(at); }
            assert!(check(&gone).is_err(), "without {node}");
        }
    }
    let mut off = board();
    off[2].2.push(("status", T("disabled")));
    assert!(check(&off).is_err(), "the bus of all of them disabled");
    let mut translated = board();
    translated.iter_mut().find(|n| n.1 == "dma-controller@4601000").unwrap().2.push(("iommus", c(&[9, 1])));
    assert_eq!(check(&translated), Err("THE DMA ENGINE'S PROFILE"));
}

#[test]
fn a_page_with_a_second_user_is_not_lent() {
    for (base, size, shared) in [(0x251_7FFC, 4, true), (0x253_6800, 0x100, true), (0x460_2FF0, 0x20, true), (0x460_0000, 0x1001, true), (0x251_8000, 0x400, false), (0x460_3000, 0x1000, false), (0x253_5000, 0xA0, false)] {
        let mut t = board();
        t.push((2, "neighbour", vec![("reg", c(&[0, base, 0, size]))]));
        assert_eq!(check(&t).is_err(), shared, "{base:#x}");
        // The same range only in the kernel's own table.
        let data = blob(&board());
        let tree = fdt::Tree::open(&data).unwrap();
        let mut records = table(&tree);
        records.add(b"other", 0, &[(base as u64, size as u64)], &[]);
        assert_eq!(audio::find(&tree, records.as_bytes()).is_err(), shared, "{base:#x} in the table");
    }
}

#[test]
fn a_handle_used_twice_names_nothing() {
    for handle in [2, 10, 11, 15] {
        let mut t = board();
        t.push((2, "twin", vec![("phandle", c(&[handle]))]));
        assert!(check(&t).is_err(), "{handle}");
    }
}

/// The CCU and the PIO as the kernel's NODE_UPDATE reaches them: a masked write returns what the register then reads.
struct Board { regs: BTreeMap<(usize, usize), u32>, writes: Vec<(usize, usize, u32, u32)>, reads_to_lock: usize, stuck: Option<(usize, usize, u32)> }
const B: Binding = Binding { ccu: 1, pins: 2, dma: 3, bus: 4, i2s: 5 };
impl Board {
    fn new(regs: &[((usize, usize), u32)]) -> Board { Board { regs: regs.iter().copied().collect(), writes: Vec::new(), reads_to_lock: 3, stuck: None } }
    /// A board fresh from U-Boot: pins at function 15, clocks closed.
    fn cold() -> Board { Board::new(&[((1, 0x280), 0x0114_7F00), ((1, 0x28C), 0x1234_5678), ((1, 0x288), 7), ((1, 0x5E4), 0x804), ((2, 0x580), 0xFFFF_FFFF), ((2, 0x5A0), 0xFFFF_FFFF), ((2, 0x5B0), 0xFFFF_FFFF),
        ((2, 0x508), 0xFFFF_FFFF), ((2, 0x528), 0xFFFF_FFFF), ((2, 0x534), 0xFFFF_FFFF)]) }
    fn at(&self, node: usize, offset: usize) -> u32 { *self.regs.get(&(node, offset)).unwrap_or(&0) }
    fn update(&mut self, node: usize, offset: usize, mask: u32, value: u32) -> Result<u32, ()> {
        assert_eq!(value & !mask, 0, "{offset:#x}: a value outside its mask");
        let mut now = self.at(node, offset);
        if mask != 0 {
            self.writes.push((node, offset, mask, value));
            now = now & !mask | value;
            // The MBUS gates' key bits read as nothing; a bit that will not change is a fault to notice.
            if offset == 0x5E4 { now &= !0x4_0302; }
            if let Some((n, o, bits)) = self.stuck { if (n, o) == (node, offset) { now = now & !bits | !value & bits; } }
        }
        if (node, offset) == (1, 0x280) {
            let running = 0xE000_0000;
            if now & running != running { now &= !(1 << 28); self.reads_to_lock = self.reads_to_lock.max(1); }
            else if mask == 0 && now & 1 << 28 == 0 { self.reads_to_lock = self.reads_to_lock.saturating_sub(1); if self.reads_to_lock == 0 { now |= 1 << 28; } }
        }
        self.regs.insert((node, offset), now);
        Ok(now)
    }
    fn open(&mut self, again: bool) -> Result<usize, Fault<()>> {
        let mut waits = 0;
        B.open(again, |n, o, m, v| self.update(n, o, m, v), || waits += 1).map(|()| waits)
    }
    /// What Linux leaves in these registers while it plays 48 kHz, as read on the board.
    fn as_linux_has_it(&self) {
        for (reg, expected) in [(0x280, 0xF914_7F00), (0x288, 0), (0x28C, 0x3000_0000), (0x1240, 0x8200_0018), (0x124C, 0x0001_0001), (0x704, 0x0001_0001)] { assert_eq!(self.at(1, reg), expected, "CCU {reg:#x}"); }
        assert_eq!(self.at(1, 0x5E4), 0x805);
        assert_eq!((self.at(2, 0x580) & 0xF_FFFF, self.at(2, 0x5A0) & 0xF_FFFF, self.at(2, 0x5B0) & 0x3FF), (0x4_4444, 0x1_1111, 0));
    }
}

#[test]
fn the_clocks_and_pins_end_as_linux_has_them_and_no_other_pin_changes() {
    let mut board = Board::cold();
    assert!(board.open(false).unwrap() > 0, "the PLL's lock is waited for");
    board.as_linux_has_it();
    assert_eq!((board.at(2, 0x580) >> 20, board.at(2, 0x5A0) >> 20, board.at(2, 0x5B0) >> 10), (0xFFF, 0xFFF, 0x3F_FFFF), "PK5 and on");
    let order = |reg: usize, bit: u32| board.writes.iter().position(|w| w.1 == reg && w.2 == bit && w.3 == bit).unwrap();
    assert!(order(0x280, 1 << 31) < order(0x280, 1 << 27) && order(0x280, 1 << 27) < order(0x1240, 1 << 31), "the PLL gives its output locked, before I2S4 takes it");
    assert!(order(0x124C, 1 << 16) < order(0x124C, 1) && order(0x704, 1 << 16) < order(0x704, 1), "reset before the gate");
    // A running PLL and an open MBUS gate are left alone, as another user of either must not see them move.
    let mut warm = Board::new(&[((1, 0x280), 0xF914_7F00), ((1, 0x28C), 0x3000_0000), ((1, 0x5E4), 0x805)]);
    assert_eq!(warm.open(false), Ok(0));
    warm.as_linux_has_it();
    assert!(warm.writes.iter().all(|w| ![0x280, 0x288, 0x28C, 0x5E4].contains(&w.1)));
}

#[test]
fn a_restart_stops_the_engine_before_anything_else() {
    let mut board = Board::cold();
    board.open(false).unwrap();
    board.writes.clear();
    board.open(true).unwrap();
    assert_eq!(board.writes[..2], [(1, 0x704, 1 << 16, 0), (1, 0x124C, 1 << 16, 0)]);
    board.as_linux_has_it();
}

#[test]
fn a_clock_that_does_not_lock_and_a_bit_that_does_not_hold_are_refused() {
    let mut never = Board::cold();
    never.reads_to_lock = usize::MAX;
    let Err(Fault::Lock(now)) = never.open(false) else { panic!("opened without a lock") };
    assert_eq!(now & 0x1800_0000, 0, "no output without a lock");
    assert!(never.writes.iter().all(|w| w.1 != 0x1240), "nothing after it");
    for (node, reg, bit) in [(1, 0x28C, 1 << 28), (1, 0x280, 1 << 30), (1, 0x5E4, 1), (1, 0x1240, 1 << 25), (1, 0x124C, 1), (1, 0x704, 1 << 16), (2, 0x5A0, 1), (2, 0x580, 1 << 18)] {
        let mut board = Board::cold();
        board.stuck = Some((node, reg, bit));
        let Err(Fault::Readback(block, offset, _)) = board.open(false) else { panic!("{reg:#x} opened") };
        assert_eq!((block, offset), (if node == 1 { Block::Ccu } else { Block::Pins }, reg));
        assert_eq!(board.writes.last().unwrap().1, reg, "nothing after the refusal");
    }
    assert_eq!(B.open(false, |_, _, _, _| Err("the page is lent"), || ()), Err(Fault::Io("the page is lent")));
}

#[test]
fn the_codecs_bus_opens_only_on_the_clock_its_divider_assumes() {
    let mut board = Board::cold();
    assert_eq!(B.open_bus(|n, o, m, v| board.update(n, o, m, v)), Ok(()));
    assert_eq!((board.at(1, 0xE9C), board.at(2, 0x508), board.at(2, 0x528), board.at(2, 0x534)), (0x1_0001, 0x66FF_FFFF, 0x00FF_FFFF, 0xFFFF_5FFF));
    assert_eq!(board.writes.len(), 5);
    for apb1 in [0x0100_0000, 0x0000_0001, 0x0700_001F] {
        let mut other = Board::new(&[((1, 0x518), apb1)]);
        assert_eq!(B.open_bus(|n, o, m, v| other.update(n, o, m, v)), Err(Fault::Clock(apb1)));
        assert!(other.writes.is_empty());
    }
}
