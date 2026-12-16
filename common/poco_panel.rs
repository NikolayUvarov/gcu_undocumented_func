//! Only the enrolled BOE panel with the POCO compositor profile gets phone defaults.

pub fn selected(slot: bool, native: (usize, usize), radius: u16) -> bool {
    slot && native == (720, 1650) && radius != 0
}

#[cfg(not(test))]
pub fn margins(slot: bool, native: (usize, usize)) -> Option<[u16; 5]> {
    if !cfg!(target_arch = "aarch64") || !slot || native != (720, 1650) { return None; }
    let display = mind::ipc::Endpoint(mind::abi::SLOT_DISPLAY);
    let area = mind::idl::wire::with_timeout(200, || mind::idl::display::safe_area(display));
    let a = area.ok()?;
    selected(slot, native, a.radius).then_some([a.top, a.right, a.bottom, a.left, a.radius])
}

#[cfg(not(test))]
#[allow(dead_code)]
pub fn enabled(slot: bool, native: (usize, usize)) -> bool {
    margins(slot, native).is_some()
}
