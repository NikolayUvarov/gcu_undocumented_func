#![no_std]
#![no_main]
// mrnpilot (`404-MRN-0011`, `404-MRN-0012`): Marain M6 cognitive-plane pilot and `#![no_std]` Rust
// baseline benchmark on MIND Core. Includes `REQUEST_CONSOLE` so launching `Other>mrnpilot` from
// `wm`'s application menu opens a console window, prints status, and exits cleanly.

extern crate alloc;

mod pilot;
mod rust_baseline;
mod wasm_no_std;

use mind::abi::BootInfo;

mind::request!(REQUEST_CONSOLE | REQUEST_BLOCKSTORE | REQUEST_OWN);

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!(
        "mrnpilot — Marain M6 cognitive-plane Wasm component pilot & #![no_std] Rust comparison (RFC 001 §15, 404-MRN-0011..0012).\n\
         Usage:\n\
           mrnpilot          print embedded component CodeIDs, status banner, and exit 0\n\
           mrnpilot check    run cognitive orchestrator, bounded supervisor, MIND-CKP format-4 checkpoint/fencing/reconcile, fault injections, and Rust baseline parity\n\
           mrnpilot bench    run side-by-side Marain Wasm vs #![no_std] Rust latency, memory, and checkpoint measurements\n\
         Note (MC-12.2, MC-12.3): verifies M5-M6 pilot behavior on the tested platform only; M7 extensions are not implemented."
    );

    let raw_args = mind::process::args_str().trim();
    let code: u32 = match raw_args {
        "" | "status" => pilot::run_banner(),
        "check" => match pilot::run_check() {
            Ok(()) => 0,
            Err(why) => {
                mind::println!("MRNPILOT CHECK: FAIL: {}", why);
                1
            }
        },
        "bench" => match pilot::run_bench() {
            Ok(()) => 0,
            Err(why) => {
                mind::println!("MRNPILOT BENCH: FAIL: {}", why);
                1
            }
        },
        other => {
            mind::println!("MRNPILOT: unknown subcommand `{}` (expected: mrnpilot [check | bench])", other);
            2
        }
    };
    mind::process::exit_with(code)
}
