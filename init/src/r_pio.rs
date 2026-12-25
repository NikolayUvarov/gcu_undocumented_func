// The A733's R_PIO page (205-KRN-0360, 205-KRN-0400). aic8800 is lent it whole for WLAN_REG_ON, and from then on the kernel
// refuses init's writes there. So what init sets on that page is set before the loan, and only through this.
use crate::a733_twi::Binding;

pub struct RPio<E> { rtc_bus: Option<Result<Result<(), usize>, E>> }

impl<E: Copy> RPio<E> {
    pub const fn new() -> Self { Self { rtc_bus: None } }
    /// R_TWI2 opened, its PL10 and PL11 on this page; done once: a second call answers what the first found.
    pub fn open_rtc_bus(&mut self, bus: &Binding, update: impl FnMut(usize, usize, u32, u32) -> Result<u32, E>) -> Result<Result<(), usize>, E> {
        *self.rtc_bus.get_or_insert_with(|| bus.open(update))
    }
    /// The page lent by `loan`, once the clock chip's bus, whose service starts later, is open. A bus that did not open is
    /// its own service's line and never stops the loan.
    pub fn lend<T>(&mut self, bus: Option<&Binding>, update: impl FnMut(usize, usize, u32, u32) -> Result<u32, E>, loan: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        if let Some(bus) = bus { let _ = self.open_rtc_bus(bus, update); }
        loan()
    }
}
