#![no_std]
#![no_main]
//! Test-only console program (QEMU `audio` suite, 000-DRV-0057): reads the levels through the plain audio client every
//! program gets from the loader, and tries to set them, which the gateway refuses (only the shell's client is badged
//! BADGE_LEVELS); and tries the microphone, which a program that did not ask for it is not lent (205-KRN-0429), and which
//! the gateway refuses the plain client, asked directly (205-DRV-0165). Never packaged into the normal OS; the shell's
//! `volume` and `mic` are APP's (000-APP-0076, 0077).
use mind::abi::*;
use mind::sys::Error;

fn said<T>(result: mind::sys::Result<T>) -> &'static str {
    match result { Ok(_) => "DONE", Err(Error::Rights) => "RIGHTS", Err(Error::NotFound) => "NOT-FOUND", Err(Error::Invalid) => "INVALID", Err(_) => "ANOTHER ERROR" }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    match mind::audio::levels() {
        Ok(l) => mind::println!("LEVELS STUB: VOLUME {} MUTED {} OUTPUT {}/{}/{} SCALED {}; GAIN {} BOOST {} OF {} QDB CAPTURE {}/{}/{} SCALED {}",
                                l.volume, l.muted, l.output.steps, l.output.step_qdb, l.output.zero, l.output.scaled,
                                l.gain, l.boost, l.boost_qdb, l.capture.steps, l.capture.step_qdb, l.capture.zero, l.capture.scaled),
        Err(e) => mind::println!("LEVELS STUB: LEVELS FAILED {:?}", e),
    }
    mind::println!("LEVELS STUB: SET-VOLUME {}, SET-GAIN {}", said(mind::audio::set_volume(50, false)), said(mind::audio::set_gain(50, true)));
    let mut heard = [0i16; 2048];
    mind::println!("LEVELS STUB: MICROPHONE {}, {}, {}", said(mind::audio::record_start()), said(mind::audio::record_read(&mut heard)), said(mind::audio::record_stop()));
    let (audio, buffer) = (mind::ipc::Endpoint::AUDIO, mind::mem::Pages::new(4096));
    let start = said(mind::idl::audio::record_start(audio));
    let read = buffer.and_then(|pages| pages.share().ok()).map_or("NO BUFFER", |cap| { let read = said(mind::idl::audio::record_read(audio, 4096, cap)); let _ = mind::ipc::drop_cap(cap); read });
    mind::println!("LEVELS STUB: RECORD-START {}, RECORD-READ {}, RECORD-STOP {}", start, read, said(mind::idl::audio::record_stop(audio)));
    mind::process::exit_with(0)
}
