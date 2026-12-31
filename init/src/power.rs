//! Permission and preparation precede shutdown, including force (100005-KRN-0401).
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal { Caller, Prepare }

pub fn authorize(badge: u16, sender: u64, shell: u64, mode: u16, required: bool, prepare: impl FnOnce() -> bool) -> Result<(), Refusal> {
    if !crate::jr510_pmic::off_allowed(badge, sender, shell, mode) { return Err(Refusal::Caller); }
    if required && !prepare() { return Err(Refusal::Prepare); }
    Ok(())
}

// Both the request and the independent reading must be fresh, in the same boot and in order.
pub fn critical(now: u64, requested: u64, sampled: u64, percent: u8, mv: u16, external: bool) -> bool {
    !external && percent <= crate::jr510_pmic::CRITICAL_PERCENT && (2000..=5000).contains(&mv)
        && requested <= sampled && sampled <= now && now - requested < 10_000
}

// Reserve one automatic PMIC attempt per boot, only at the point of the call.
pub fn begin_prepare(automatic: bool, attempted: &mut bool) -> bool {
    !automatic || !core::mem::replace(attempted, true)
}
