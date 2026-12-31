//! The test packager only admits the exact diagnostic permissions agreed for A733.
use crate::policy::{Ask, Policy};

pub const PROFILE: &[u8] = include_bytes!("live.policy");

pub fn check(bytes: &[u8]) -> Result<(), &'static str> {
    let p = Policy::parse(bytes).map_err(|_| "invalid A733 Live policy")?;
    let actions = [Ask::Log("ring"), Ask::Log("boot"), Ask::Screen, Ask::Reboot];
    if !p.agent() || usize::from(p.rules()) != actions.len() + 1 || actions.iter().any(|&a| p.decide(a).is_err()) {
        return Err("A733 Live needs agent on, ring and boot logs, screen and reboot only");
    }
    Ok(())
}
