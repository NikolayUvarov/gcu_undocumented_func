#![no_std]
#![no_main]
//! Test-only console program (QEMU `hubupdate` suite, 100003-APP-0151): asks for the updater's reading client
//! (REQUEST_UPDATE_READ, SLOT_UPDATE_READ) and says what `status` gives through it, then that `fetch` through it is
//! denied (update.wit 2.1, 100003-UPD-0052's third criterion). Never packaged into the normal OS; the program the client
//! is for is `improve`.
use mind::abi::*;
use mind::idl::update;
use mind::ipc::Endpoint;

mind::request!(REQUEST_CONSOLE | REQUEST_UPDATE_READ);

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    if mind::dev::cap_info(SLOT_UPDATE_READ).0 != CAP_KIND_ENDPOINT { mind::println!("UPDREAD STUB: NO READING CLIENT LENT"); mind::process::exit_with(3) }
    let client = Endpoint(SLOT_UPDATE_READ);
    match update::status(client) {
        Ok(state) => mind::println!("UPDREAD STUB: STATUS: SLOT {} RUNNING {} STAGED {}", if state.slot == 0 { '-' } else { state.slot as char }, state.running, state.staged),
        Err(error) => mind::println!("UPDREAD STUB: STATUS FAILED ({:?})", error),
    }
    match update::fetch(client) {
        Ok(Ok(version)) => mind::println!("UPDREAD STUB: FETCH STAGED {version}: NOT DENIED"),
        Ok(Err(update::Error::Denied)) => mind::println!("UPDREAD STUB: FETCH DENIED"),
        Ok(Err(error)) => mind::println!("UPDREAD STUB: FETCH REFUSED OTHERWISE ({:?})", error),
        Err(error) => mind::println!("UPDREAD STUB: FETCH FAILED ({:?})", error),
    }
    mind::process::exit_with(0)
}
