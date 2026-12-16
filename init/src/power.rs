//! Permission and preparation precede shutdown, including force (100005-KRN-0401).
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal { Caller, Prepare }

pub fn authorize(badge: u16, sender: u64, shell: u64, mode: u16, required: bool, prepare: impl FnOnce() -> bool) -> Result<(), Refusal> {
    if !crate::jr510_pmic::off_allowed(badge, sender, shell, mode) { return Err(Refusal::Caller); }
    if required && !prepare() { return Err(Refusal::Prepare); }
    Ok(())
}
