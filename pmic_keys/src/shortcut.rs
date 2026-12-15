//! Power input for the focus owner (100005-MOB-0062). No event goes to a foreground application.
use crate::abi::{input_event, KEY_MENU, MOD_SHIFT};
use crate::keys::Out;

pub fn send<E>(event: Out, mut input: impl FnMut(usize, usize, bool) -> Result<(), E>) -> bool {
    let mods = match event {
        Out::PowerTap => MOD_SHIFT,
        Out::PowerHeld => {
            if input(0, 0, true).is_err() { return false; }
            0
        }
        _ => return false,
    };
    for pressed in [true, false] {
        if input(0, input_event(0, KEY_MENU, mods, pressed, 0), false).is_err() { return false; }
    }
    true
}
