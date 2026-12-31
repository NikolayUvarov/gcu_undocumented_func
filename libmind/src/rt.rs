//! Program runtime: panic handler (log + exit instead of spinning forever).
use core::panic::PanicInfo;

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    let mut text = crate::util::FixedBuf::<256>::new();
    let _ = core::fmt::write(&mut text, format_args!("PANIC: {}\n", info.message()));
    crate::process::log(text.as_bytes());
    crate::process::exit()
}
