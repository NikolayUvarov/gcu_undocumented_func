#![no_std]
#![no_main]
//! Test-only windowed program (QEMU `wm` suite, 000-APP-0302): it asks the broker for a pixel window with room for
//! 800 × 480 and says its size, 160 × 96, only 300 ms later, and its title, with the time that took in ms, 400 ms after
//! that; `latewin never` says neither. It ends with its window. Never packaged into the normal OS.
extern crate alloc;
use mind::abi::{BootInfo, SLOT_WINDOW};
use mind::idl::window::{self as api, Kind};
use mind::ipc::Endpoint;
use mind::mem::Mapping;
use mind::window::{Surface, STATE_CLOSE};

mind::request!(REQUEST_WINDOW);
const BROKER: Endpoint = Endpoint(SLOT_WINDOW);
const RECEIVE: usize = 9;

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let since = mind::time::uptime_ms();
    let Ok(Ok(id)) = api::create(BROKER, Kind::Pixels, 800, 480) else { mind::println!("[LATEWIN] NO WINDOW"); return };
    if !matches!(api::surface(BROKER, id, RECEIVE), Ok(Ok(()))) { mind::println!("[LATEWIN] NO SURFACE"); return; }
    let Ok(mapping) = Mapping::new(RECEIVE) else { mind::println!("[LATEWIN] NOT MAPPED"); return };
    let _ = mind::ipc::drop_cap(RECEIVE); // the mapping keeps the memory
    let surface = unsafe { Surface::new(mapping.as_ptr::<u8>(), mapping.len()) };
    if mind::process::args_str().trim() != "never" {
        mind::time::sleep(300);
        surface.set_size(160, 96);
        surface.changed(None);
        mind::time::sleep(400);
        surface.set_title(&alloc::format!("latewin {}", mind::time::uptime_ms() - since));
        surface.changed(None);
    }
    while surface.state() != STATE_CLOSE { mind::time::sleep(100); }
}
