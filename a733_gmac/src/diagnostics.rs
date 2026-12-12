// Optional bounded hardware diagnostics: Ethernet/IP headers and DHCP integrity, never packet payloads.
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use crate::controller::Bus;
static RX_STARVED: AtomicU32 = AtomicU32::new(0);
static TX: AtomicU32 = AtomicU32::new(0);
static RX: AtomicU32 = AtomicU32::new(0);
static DHCP: AtomicU32 = AtomicU32::new(0);
static SNAPSHOTS: AtomicU32 = AtomicU32::new(0);
static LAST: AtomicU64 = AtomicU64::new(0);
fn word(v: &[u8], i: usize) -> u16 { u16::from_be_bytes([v[i], v[i + 1]]) }
fn sum(v: &[u8], mut s: u32) -> u32 {
    for p in v.chunks(2) { s += (p[0] as u32) << 8 | p.get(1).copied().unwrap_or(0) as u32; }
    while s > 0xffff { s = (s & 0xffff) + (s >> 16); }
    s
}
pub fn frame(tx: bool, f: &[u8]) {
    if f.len() < 14 { return; }
    let count = if tx { &TX } else { &RX };
    let sampled = count.load(Relaxed) < 8;
    if sampled {
        count.fetch_add(1, Relaxed);
        mind::println!("[A733_GMAC] {} FRAME LEN={} ETH={:04X} SRC={:02X?} DST={:02X?}", if tx { "TX" } else { "RX" }, f.len(), word(f, 12), &f[6..12], &f[..6]);
    }
    if word(f, 12) != 0x0800 || f.len() < 34 || f[14] >> 4 != 4 || f[23] != 17 { return; }
    let header = ((f[14] & 15) as usize) * 4;
    let u = 14 + header;
    if header < 20 || f.len() < u + 8 { return; }
    if !matches!((word(f, u), word(f, u + 2)), (67, 68) | (68, 67)) || DHCP.load(Relaxed) >= 16 { return; }
    DHCP.fetch_add(1, Relaxed);
    let n = word(f, u + 4) as usize;
    let complete = n >= 8 && u + n <= f.len();
    let valid = complete && (word(f, u + 6) == 0 || sum(&f[u..u+n], sum(&f[26..34], 17 + n as u32)) == 0xffff);
    mind::println!("[A733_GMAC] {} DHCP IP_LEN={} FRAME={} IP_SUM={:04X} UDP_LEN={} COMPLETE={} UDP_VALID={} PORTS={}/{}", if tx { "TX" } else { "RX" }, word(f, 16), f.len(), sum(&f[14..u], 0), n, complete, valid, word(f, u), word(f, u + 2));
}
// Channel status is sticky until acknowledged, so count observations, not packets.
pub fn observe(status: u32) {
    if status & (1 << 7) != 0 { RX_STARVED.fetch_add(1, Relaxed); }
}
pub fn pressure(bus: &mut impl Bus) {
    mind::println!("[A733_GMAC] RX RBU OBSERVED={} FIFO OVERFLOW={} CRC={} MMC CONTROL={:08X}", RX_STARVED.load(Relaxed), bus.read(0x7d4), bus.read(0x794), bus.read(0x700));
}
pub fn snapshot(bus: &mut impl Bus) {
    let now = bus.now();
    if SNAPSHOTS.load(Relaxed) >= 12 || now.saturating_sub(LAST.load(Relaxed)) < 5000 { return; }
    LAST.store(now, Relaxed); SNAPSHOTS.fetch_add(1, Relaxed);
    mind::println!("[A733_GMAC] MMC CONTROL={:08X} TX_GB={} TX_GOOD={} RX_GB={} RX_CRC={} DMA={:08X}", bus.read(0x700), bus.read(0x718), bus.read(0x768), bus.read(0x780), bus.read(0x794), bus.read(0x1160));
}
