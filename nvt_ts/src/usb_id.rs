//! POCO C40 bench only. Read GPIO61 from its existing mapping without ever changing the USB role.
use crate::ssi::{gpio_ddr, gpio_ext, gpio_span, Bus};

const ID: u8 = 61;
const PERIOD_MS: usize = 100;
const WINDOW_MS: usize = 20 * 60 * 1000;
const MAX_REPORTS: u8 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal { Low, High, Output, Unstable }

pub struct Observer {
    start: usize,
    next: usize,
    candidate: Option<Signal>,
    samples: u8,
    last: Option<Signal>,
    reports: u8,
}

impl Observer {
    pub fn start(selected: Option<&str>, lv: bool, cs: u8, irq: u8, span: usize, now: usize) -> Option<Self> {
        if selected != Some("gpio61") || !lv || (cs, irq) != (65, 9) || span < gpio_span(ID) { return None; }
        Some(Self { start: now, next: now, candidate: None, samples: 0, last: None, reports: 0 })
    }

    // Use a read callback so even the diagnostic cannot drive the pin, set bias or change its direction.
    pub fn poll(&mut self, now: usize, mut read: impl FnMut(usize) -> u32) -> Option<Signal> {
        if now < self.next || now - self.start >= WINDOW_MS || self.reports == MAX_REPORTS { return None; }
        if now - self.next >= PERIOD_MS { self.samples = 0; }
        self.next = now.saturating_add(PERIOD_MS);
        let output = 1 << (ID % 16);
        let before = read(gpio_ddr(ID));
        let ext = read(gpio_ext(ID));
        let after = read(gpio_ddr(ID));
        let signal = if before == u32::MAX || after == u32::MAX || ext == u32::MAX || (before ^ after) & output != 0 {
            Signal::Unstable
        } else if before & output != 0 { Signal::Output }
        else if ext & (1 << (ID % 32)) != 0 { Signal::High }
        else { Signal::Low };
        if self.candidate != Some(signal) { self.candidate = Some(signal); self.samples = 0; }
        self.samples = self.samples.saturating_add(1);
        if self.samples < 3 || self.last == Some(signal) { return None; }
        self.last = Some(signal);
        self.reports += 1;
        Some(signal)
    }

    pub fn sample(&mut self, now: usize, bus: &mut impl Bus) -> Option<Signal> {
        self.poll(now, |reg| bus.gpio_read(reg))
    }
}
