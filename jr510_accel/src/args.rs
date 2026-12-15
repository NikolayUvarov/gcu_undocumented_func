//! Command-line argument parser for `jr510_accel` (100005-MOB-0046).
//! Format: `snps,designware-i2c clock=66666667 bus-hz=400000 poll-ms=100 mount=1,0,0,0,1,0,0,0,1 lock=off allow180=off`.
//! No `mind` dependency: tested in tests/jr510_accel_host.rs.
#![allow(dead_code)]

use crate::chip::MountMatrix;

pub const COMPATIBLE: &str = "snps,designware-i2c";
pub const DEFAULT_CLOCK_HZ: u32 = 66_666_667;
pub const DEFAULT_BUS_HZ: u32 = 400_000;
pub const DEFAULT_POLL_MS: u32 = 100;
pub const DEFAULT_SETTLE: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Args<'a> {
    pub compatible: &'a str,
    pub clock_hz: Option<u32>,
    pub bus_hz: u32,
    pub poll_ms: u32,
    pub settle: u8,
    pub mount: MountMatrix,
    mount_supplied: bool,
    pub locked: bool,
    pub allow_180: bool,
}

fn parse_u32(s: &str) -> Option<u32> {
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).ok()
    } else {
        s.parse::<u32>().ok()
    }
}

fn parse_bool(s: &str) -> Option<bool> {
    match s {
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

pub fn parse(raw: &str) -> Args<'_> {
    let mut out = Args {
        compatible: "",
        clock_hz: None,
        bus_hz: DEFAULT_BUS_HZ,
        poll_ms: DEFAULT_POLL_MS,
        settle: DEFAULT_SETTLE,
        mount: MountMatrix::IDENTITY,
        mount_supplied: false,
        locked: false,
        allow_180: false,
    };
    let mut tokens = raw.split_whitespace();
    if let Some(first) = tokens.next() {
        if !first.contains('=') {
            out.compatible = first;
        } else {
            apply_kv(&mut out, first);
        }
    }
    for tok in tokens {
        apply_kv(&mut out, tok);
    }
    out
}

fn apply_kv(out: &mut Args<'_>, tok: &str) {
    let Some((k, v)) = tok.split_once('=') else { return };
    match k {
        "clock" => {
            if let Some(hz) = parse_u32(v) {
                out.clock_hz = Some(hz);
            }
        }
        "bus-hz" => {
            if let Some(hz) = parse_u32(v) {
                out.bus_hz = hz;
            }
        }
        "poll-ms" => {
            if let Some(ms) = parse_u32(v) {
                out.poll_ms = ms.clamp(20, 2000);
            }
        }
        "settle" => {
            if let Some(n) = parse_u32(v) {
                out.settle = n.clamp(1, 20) as u8;
            }
        }
        "mount" => {
            if let Some(mat) = MountMatrix::parse(v) {
                out.mount = mat;
                out.mount_supplied = true;
            }
        }
        "lock" => {
            if let Some(b) = parse_bool(v) {
                out.locked = b;
            }
        }
        "allow180" => {
            if let Some(b) = parse_bool(v) {
                out.allow_180 = b;
            }
        }
        _ => {}
    }
}

impl Args<'_> {
    // Only the SC7A20 mounting was measured on frost. Preserve explicit board overrides.
    pub fn mount_for(&self, kind: crate::chip::ChipKind) -> MountMatrix {
        if !self.mount_supplied && kind == crate::chip::ChipKind::Sc7a20 {
            MountMatrix { m: [[-1, 0, 0], [0, -1, 0], [0, 0, 1]] }
        } else {
            self.mount
        }
    }
}
