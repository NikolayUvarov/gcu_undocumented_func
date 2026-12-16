//! Only the enrolled BOE panel with the POCO compositor profile gets phone defaults.

pub fn selected(slot: bool, native: (usize, usize), radius: u16) -> bool {
    slot && native == (720, 1650) && radius != 0
}

#[cfg(not(test))]
pub fn enabled(slot: bool, native: (usize, usize)) -> bool {
    if !cfg!(target_arch = "aarch64") || !slot || native != (720, 1650) { return false; }
    let display = mind::ipc::Endpoint(mind::abi::SLOT_DISPLAY);
    let area = mind::idl::wire::with_timeout(200, || mind::idl::display::safe_area(display));
    area.is_ok_and(|a| selected(slot, native, a.radius))
}
