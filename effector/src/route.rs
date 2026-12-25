// Only the paired dual-link POCO build samples the route at HTTP request boundaries (100005-MOB-0088).
pub const fn enabled(arm: bool, usb: Option<&str>, station: Option<&str>, bench: Option<&str>) -> bool {
    arm && matches!(usb, Some(s) if matches!(s.as_bytes(), b"1"))
        && matches!(station, Some(s) if matches!(s.as_bytes(), b"1")) && bench.is_none()
}

pub fn sample(tracked: bool, last: bool) -> bool { tracked && !last }

// Require one usable default. An ambiguous or failed query never invalidates a working connection.
pub fn selected(mut defaults: impl Iterator<Item = (u8, bool)>) -> Option<u8> {
    let (card, ready) = defaults.next()?;
    (ready && defaults.next().is_none()).then_some(card)
}

// None at connect time means that the cached socket's origin is unknown. Renew it once when a default appears.
pub fn renew(opened: Option<u8>, selected: Option<u8>) -> bool {
    selected.is_some() && opened != selected
}

// Fixed labels only. No URL, TLS data or command contents enter this diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction { Send, Receive }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure { Deadline, Stopped, TlsTimeout, Tls, Ipc }

pub fn check(now: u64, deadline: u64, stopped: impl FnOnce() -> bool) -> Result<(), Failure> {
    if now >= deadline { return Err(Failure::Deadline); }
    if stopped() { return Err(Failure::Stopped); }
    Ok(())
}

pub fn diagnostic(paired: bool, last: impl FnOnce() -> bool, direction: Direction, cause: Failure)
    -> Option<(Direction, Failure)> {
    (paired && !last()).then_some((direction, cause))
}
