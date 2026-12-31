#![no_std]
#![no_main]
// Ring 3 USB HID class driver (issue 164): keyboards, mice and tablets through usb_host (idl/usb.wit; its client
// with the HID badge in SLOT_DEV0 can claim only HID interfaces). A keyboard is put in the boot protocol and its
// reports become PS/2 set 1 scan codes for the shared decoder (mind::keys), with key repeat done here, as a USB
// keyboard leaves it to the host; the driver serves the keyboard service (idl/keyboard.wit) as ps2_kbd does. Every
// keyboard's lights show the decoder's Num, Caps and Scroll Lock (000-DRV-0070). A pointing device's reports, laid out
// by its report descriptor, become pointer events for the focused task. Devices are claimed as they come; one that
// goes away is let go. A MacBook's trackpad goes by the user's settings, data/input/trackpad.conf, read through the
// read-only scope in SLOT_INPUT_SETTINGS at start and every 2 s (700-BLT-0014).
use mind::abi::{self, BootInfo, SLOT_DEV0};
mod touch;
use mind::hid::{report_descriptor_length, wellspring, GestureSettings, Keyboard, Pointer, Trackpad, LIGHTS_REQUEST, WELLSPRING_LONGEST, WELLSPRING_MODE};
use mind::idl::{keyboard, wire};
use mind::ipc::Endpoint;
use mind::keys::{Locks, Ps2};
use mind::sys::Error;
use mind::usb::{Host, Interface};

const RECEIVED_CAP: usize = 9;
const POLL_MS: u32 = 10;
const CLAIM_MS: u64 = 500; // how often new devices are looked for
const MAX_DEVICES: usize = 8; // a MacBook Pro holds four: two keyboards, a mouse, the trackpad (211-DRV-0018)
const RETRY_MS: u64 = 5000; // an interface that could not be set up is tried again this often
const RETRIES: u8 = 5;
const SHOWN: u8 = 3; // a pointer's first reports are logged, for a mouse that does not move the cursor (211-DRV-0003)
const DECLINED: usize = 8; // interfaces this driver does not serve, kept claimed so that usb_host does not offer them again
const SWITCH_AFTER_MS: u64 = 1000; // a trackpad's mode switch waits until its device's other interfaces are set up
const SWITCH_GAP_MS: usize = 250; // between reading and writing the mode: the device takes it in its own time (FreeBSD's wsp)
const FINGERS_HOLD_MS: u64 = 300; // a trackpad's mouse interface is ignored this long after a packet of fingers
const PADS: usize = 2;
const LENGTHS: usize = 6; // a trackpad's first packet of each length is logged

enum Kind { Keyboard(Keyboard), Touch(touch::Touch), Pointer(Pointer), Trackpad(Trackpad) }
// `switch`: a trackpad's mode switch still to make, through interface 0's handle, at a time; `seen`: its packet lengths;
// `dark`: a keyboard that refused its lights, not sent them again; `since`: when it was set up.
struct Device { handle: u32, info: Interface, endpoint: u8, kind: Kind, complained: bool, shown: u8, ids: [u64; 4], misses: u8, switch: Option<(u32, u64)>, seen: [u16; LENGTHS], dark: bool, since: u64 }
// An interface kept claimed after its setup failed, so that the others are claimed meanwhile.
struct Failed { handle: u32, info: Interface, at: u64, tries: u8 }

// The report IDs a report descriptor declares, as a set.
fn report_ids(descriptor: &[u8]) -> [u64; 4] {
    let (mut ids, mut at) = ([0u64; 4], 0);
    while at < descriptor.len() {
        let prefix = descriptor[at];
        if prefix == 0xFE { at += 3 + descriptor.get(at + 1).copied().unwrap_or(0) as usize; continue; }
        if prefix & 0xFC == 0x84 { if let Some(&id) = descriptor.get(at + 1) { ids[id as usize / 64] |= 1 << (id % 64); } }
        at += 1 + [0, 1, 2, 4][(prefix & 3) as usize];
    }
    ids
}

// Sets up a claimed HID interface: the boot protocol for a boot keyboard; for anything else the report descriptor
// says where X and Y are (the boot protocol for a boot mouse whose descriptor cannot be read). Err(None): not a device
// this driver serves; Err(Some): a request failed.
// `keyboard`: the handle of interface 0 of the same device when this driver holds it (an Apple trackpad's mode switch
// goes there).
fn setup(host: &mut Host, handle: u32, info: &Interface, first: bool, keyboard: Option<u32>, now: u64, settings: GestureSettings) -> Result<Device, Option<Error>> {
    let endpoint = info.endpoints().iter().find(|e| e.is_interrupt() && e.is_in()).ok_or(None)?.address;
    let (number, name) = (info.number as u16, (info.vendor, info.product));
    // Each interface claimed, for a machine whose keys do not arrive (211-DRV-0003).
    if first { mind::println!("[USB_HID] {:04X}:{:04X} INTERFACE {}: SUBCLASS {} PROTOCOL {}, ENDPOINT {:02X}", name.0, name.1, number, info.subclass, info.protocol, endpoint); }
    let device = |kind, ids| Device { handle, info: *info, endpoint, kind, complained: false, shown: 0, ids, misses: 0, switch: None, seen: [0; LENGTHS], dark: false, since: now };
    // An Apple trackpad (211-DRV-0018): its vendor interface gives every finger once the device is in its multitouch
    // mode, switched a little later. Its mouse interface serves all the same, and is ignored while fingers arrive.
    if wellspring(name.0, name.1) && info.subclass == 0 && info.protocol == 0 {
        let Some(control) = keyboard else { mind::println!("[USB_HID] {:04X}:{:04X} TRACKPAD: INTERFACE 0 NOT HELD, THE MOUSE INTERFACE SERVES", name.0, name.1); return Err(None) };
        // Its report descriptor, for packets that are not fingers.
        if first { if let Ok(n) = host.control(handle, 0x81, 6, 0x2200, number, 1024) { dump(name, "TRACKPAD REPORT DESCRIPTOR", &host.buffer()[..n]); } }
        mind::println!("[USB_HID] {:04X}:{:04X} TRACKPAD: FINGERS FROM ENDPOINT {:02X} AFTER THE MODE SWITCH IN {} MS", name.0, name.1, endpoint, SWITCH_AFTER_MS);
        let mut pad = Trackpad::new();
        pad.configure(settings);
        return Ok(Device { switch: Some((control, now + SWITCH_AFTER_MS)), ..device(Kind::Trackpad(pad), [0; 4]) });
    }
    // SET_IDLE 0: reports only on change. Refused by many; one that gives no answer to this nor to the next request has none
    // to the rest either, and each is waited for by every device of usb_host (211-DRV-0008).
    let mute = |error: &Error| matches!(error, Error::Other(abi::ERR_TIMEOUT));
    let idle = host.control(handle, 0x21, 0x0A, 0, number, 0);
    let silent = idle.is_err_and(|e| mute(&e));
    if info.subclass == 1 && info.protocol == 1 {
        host.control(handle, 0x21, 0x0B, 0, number, 0).map_err(Some)?; // SET_PROTOCOL boot
        mind::println!("[USB_HID] {:04X}:{:04X} KEYBOARD", name.0, name.1);
        return Ok(device(Kind::Keyboard(Keyboard::new()), [0; 4]));
    }
    // The report descriptor at the length the configuration names; without it, 1024 bytes, then 255 if nothing came
    // (a firmware that reads only wLength's low byte took 1024 for 0, 211-DRV-0008).
    let named = report_length(host, handle, info.number);
    let asked = named.unwrap_or(1024);
    let mut length = host.control(handle, 0x81, 6, 0x2200, number, asked);
    if named.is_none() && matches!(length, Ok(0)) { length = host.control(handle, 0x81, 6, 0x2200, number, 255); }
    if let Err(error) = length { if silent && mute(&error) { return Err(Some(error)); } }
    // Logged once, for a pointer whose layout is read wrong (211-DRV-0008: a mouse that moved only sideways).
    if first { if let Ok(n) = length { dump(name, if named.is_some() { "REPORT DESCRIPTOR" } else { "REPORT DESCRIPTOR (ITS LENGTH NOT IN THE CONFIGURATION)" }, &host.buffer()[..n]); } }
    if length.is_ok_and(|n| touch::Touch::matches(name.0, name.1, info.number, &host.buffer()[..n])) {
        host.control(handle, 0x21, 0x0B, 1, number, 0).map_err(Some)?;
        mind::println!("[USB_HID] {:04X}:{:04X} TOUCHSCREEN: PRIMARY CONTACT, REPORT 21, 800x480", name.0, name.1);
        return Ok(device(Kind::Touch(touch::Touch::default()), [0; 4]));
    }
    let (parsed, ids) = match length { Ok(n) => (Pointer::parse(&host.buffer()[..n]), report_ids(&host.buffer()[..n])), Err(_) => (None, [0; 4]) };
    let pointer = match (parsed, length) {
        // The firmware may have left a boot device in the boot protocol, whose reports the descriptor does not describe.
        (Some(pointer), _) => { if info.subclass == 1 { let _ = host.control(handle, 0x21, 0x0B, 1, number, 0); } pointer }
        (None, _) if info.subclass == 1 && info.protocol == 2 => { host.control(handle, 0x21, 0x0B, 0, number, 0).map_err(Some)?; Pointer::boot() }
        (None, Err(error)) => return Err(Some(error)),
        (None, Ok(_)) => { mind::println!("[USB_HID] {:04X}:{:04X} NEITHER KEYBOARD NOR POINTER, LEFT ALONE", name.0, name.1); return Err(None) }
    };
    let protocol = match (parsed, length) { (Some(_), _) => "REPORT PROTOCOL", (None, Ok(_)) => "BOOT PROTOCOL (NO X AND Y IN ITS DESCRIPTOR)", (None, Err(_)) => "BOOT PROTOCOL (ITS DESCRIPTOR NOT READ)" };
    mind::println!("[USB_HID] {:04X}:{:04X} {}: ID {}, X AT BIT {} ({} BITS), Y AT BIT {} ({} BITS), {}", name.0, name.1,
                   if pointer.absolute { "TABLET" } else { "MOUSE" }, pointer.id, pointer.x.offset, pointer.x.size, pointer.y.offset,
                   pointer.y.size, protocol);
    Ok(device(Kind::Pointer(pointer), ids))
}

// The length of interface `number`'s report descriptor from its device's configuration descriptor, read at its own
// length (9 bytes, then wTotalLength).
fn report_length(host: &mut Host, handle: u32, number: u8) -> Option<u16> {
    host.control(handle, 0x80, 6, 0x0200, 0, 9).ok().filter(|&n| n == 9)?;
    let total = u16::from_le_bytes([host.buffer()[2], host.buffer()[3]]).clamp(9, mind::usb::CONTROL_MAX as u16);
    let n = host.control(handle, 0x80, 6, 0x0200, 0, total).ok()?;
    report_descriptor_length(&host.buffer()[..n], number)
}

// For an interface being set up: the handle of interface 0 of its device when held as a keyboard.
fn held(devices: &[Option<Device>], info: &Interface) -> Option<u32> {
    let same = |d: &&Device| d.info.vendor == info.vendor && d.info.product == info.product && d.info.speed == info.speed;
    devices.iter().flatten().filter(same).find(|d| d.info.number == 0 && matches!(d.kind, Kind::Keyboard(_))).map(|d| d.handle)
}

// Each keyboard's lights to `locks` where it was sent others or none (000-DRV-0070). One that refuses the report is
// logged and not sent it again, its keys still read; a gone one is let go by the next poll.
fn show_locks(host: &mut Host, devices: &mut [Option<Device>], locks: Locks) {
    let (request_type, request, value) = LIGHTS_REQUEST;
    let on = |lit: bool| if lit { "ON" } else { "OFF" };
    for device in devices.iter_mut().flatten().filter(|d| !d.dark) {
        let Kind::Keyboard(keyboard) = &mut device.kind else { continue };
        let Some(report) = keyboard.show(locks) else { continue };
        let name = (device.info.vendor, device.info.product);
        host.buffer_mut()[0] = report;
        match host.control(device.handle, request_type, request, value, device.info.number as u16, 1) {
            Ok(_) => mind::println!("[USB_HID] {:04X}:{:04X} LOCK LIGHTS: NUM {}, CAPS {}, SCROLL {} (REPORT {:02X})", name.0, name.1, on(locks.num), on(locks.caps), on(locks.scroll), report),
            Err(Error::NotFound | Error::Peer) => {}
            Err(error) => { device.dark = true; mind::println!("[USB_HID] {:04X}:{:04X} LOCK LIGHTS REFUSED (REPORT {:02X}): {:?}, NOT SENT AGAIN", name.0, name.1, report, error); }
        }
    }
}

// Bytes for the log, 32 a line.
fn dump(name: (u16, u16), what: &str, bytes: &[u8]) {
    mind::println!("[USB_HID] {:04X}:{:04X} {}: {} BYTES", name.0, name.1, what, bytes.len());
    for line in bytes[..bytes.len().min(160)].chunks(32) { mind::println!("[USB_HID]   {:02X?}", line); }
}

// A trackpad's multitouch mode (211-DRV-0018): interface 0's feature report read, byte 0 set, written back, and read
// again for the log. False: refused.
fn switch(host: &mut Host, control: u32, name: (u16, u16)) -> bool {
    let (value, length, on) = WELLSPRING_MODE;
    let n = (length as usize).min(8);
    let read = |host: &mut Host| host.control(control, 0xA1, 0x01, value, 0, length).ok().filter(|&got| got == n).map(|_| {
        let mut mode = [0u8; 8]; mode[..n].copy_from_slice(&host.buffer()[..n]); mode
    });
    let Some(mode) = read(host) else { mind::println!("[USB_HID] {:04X}:{:04X} TRACKPAD: MODE NOT READ, MOUSE MODE KEPT", name.0, name.1); return false };
    mind::time::sleep(SWITCH_GAP_MS);
    host.buffer_mut()[..n].copy_from_slice(&mode[..n]);
    host.buffer_mut()[0] = on;
    if host.control(control, 0x21, 0x09, value, 0, length).is_err() { mind::println!("[USB_HID] {:04X}:{:04X} TRACKPAD: MODE SWITCH REFUSED, MOUSE MODE KEPT", name.0, name.1); return false; }
    mind::time::sleep(SWITCH_GAP_MS);
    let after = read(host);
    mind::println!("[USB_HID] {:04X}:{:04X} TRACKPAD: MODE {:02X?} WRITTEN WITH BYTE 0 = {:02X}, READ BACK {:02X?}", name.0, name.1, &mode[..n], on, after.as_ref().map(|a| &a[..n]));
    true
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let Ok(mut host) = Host::new(Endpoint(SLOT_DEV0)) else { mind::println!("[USB_HID] NO MEMORY"); return };
    let mut devices: [Option<Device>; MAX_DEVICES] = [const { None }; MAX_DEVICES];
    let mut failed: [Option<Failed>; MAX_DEVICES] = [const { None }; MAX_DEVICES];
    // Released, an interface comes straight back from claim: one not ours is kept here instead (211-DRV-0016, the
    // MacBook Pro's keyboard interface 1 was claimed and released without end).
    let mut declined = [0u32; DECLINED]; let mut declined_count = 0;
    let mut decoder = Ps2::new();
    let mut claimed_at = 0u64;
    let mut soon = 0u8; // failures soon after a setup, in a row
    // A trackpad's last packet of fingers, by vendor and product: its device's mouse interface is ignored meanwhile.
    let mut pads = [(0u16, 0u16, 0u64); PADS];
    let again = || mind::time::uptime_ms() as u64 + RETRY_MS; // after a try's end: its requests may have taken seconds
    let deliver = |decoder: &mut Ps2, byte: u8| { if let Some(event) = decoder.feed(byte) { mind::keyboard::deliver("USB_HID", decoder, event); } };
    // The trackpad's settings: a change of the file applies to every trackpad at once.
    let mut settings = mind::trackpad_conf::Reader::new("[USB_HID]");
    loop {
        let now = mind::time::uptime_ms() as u64;
        if let Some(changed) = settings.poll(now) {
            for device in devices.iter_mut().flatten() { if let Kind::Trackpad(pad) = &mut device.kind { pad.configure(changed); } }
        }
        // Interfaces that failed: tried again now and then; one whose device is gone, or that failed every time, is given back.
        for entry in failed.iter_mut() {
            let Some(retry) = entry.as_mut().filter(|f| now >= f.at) else { continue };
            let Some(free) = devices.iter().position(Option::is_none) else { break };
            let keyboard = held(&devices, &retry.info);
            match setup(&mut host, retry.handle, &retry.info, false, keyboard, now, settings.settings()) {
                Ok(device) => { devices[free] = Some(device); *entry = None; }
                Err(Some(error)) if retry.tries < RETRIES && !matches!(error, Error::NotFound | Error::Peer) => { retry.tries += 1; retry.at = again(); }
                Err(error) => {
                    mind::println!("[USB_HID] {:04X}:{:04X} INTERFACE {} GIVEN UP: {:?}", retry.info.vendor, retry.info.product, retry.info.number, error);
                    // Kept claimed like one not ours, so that it is not set up again at the next look.
                    if declined_count < DECLINED && !matches!(error, Some(Error::NotFound | Error::Peer)) { declined[declined_count] = retry.handle; declined_count += 1; } else { let _ = host.release(retry.handle); }
                    *entry = None;
                }
            }
        }
        // New interfaces: claimed until there are none; one that cannot be used is given back, one that failed kept to retry.
        if now >= claimed_at + CLAIM_MS || claimed_at == 0 {
            claimed_at = now.max(1);
            while let Some(free) = devices.iter().position(Option::is_none) {
                let Ok((handle, info)) = host.claim() else { break };
                let keyboard = held(&devices, &info);
                match setup(&mut host, handle, &info, true, keyboard, now, settings.settings()) {
                    Ok(device) => devices[free] = Some(device),
                    Err(Some(error)) if !matches!(error, Error::NotFound | Error::Peer) => {
                        mind::println!("[USB_HID] {:04X}:{:04X} INTERFACE {} NOT SET UP: {:?}, TRIED AGAIN IN {} S", info.vendor, info.product, info.number, error, RETRY_MS / 1000);
                        match failed.iter_mut().find(|f| f.is_none()) {
                            Some(slot) => *slot = Some(Failed { handle, info, at: again(), tries: 1 }),
                            None => { let _ = host.release(handle); break } // given back, and not claimed again before the next look
                        }
                    }
                    Err(_) if declined_count < DECLINED => { declined[declined_count] = handle; declined_count += 1; }
                    Err(_) => { let _ = host.release(handle); break } // not claimed again before the next look
                }
            }
        }
        for entry in devices.iter_mut() {
            let Some(device) = entry.as_mut() else { continue };
            if let Some((control, at)) = device.switch {
                if now < at { continue; }
                device.switch = None;
                switch(&mut host, control, (device.info.vendor, device.info.product));
            }
            let mut events = [[0u8; WELLSPRING_LONGEST as usize]; 8]; let mut lengths = [0usize; 8]; let mut count = 0;
            let mut keep = |report: &[u8]| {
                if count < 8 { let n = report.len().min(WELLSPRING_LONGEST as usize); events[count][..n].copy_from_slice(&report[..n]); lengths[count] = n; count += 1; }
            };
            // Drain every touch frame, including an up event at the end of a long batch.
            let result = if let Kind::Touch(screen) = &mut device.kind {
                host.reports(device.handle, device.endpoint, |report| {
                    let down = screen.pressed();
                    if let Some(event) = screen.event(report) {
                        let sent = mind::dev::input_key(event, event, false);
                        if device.shown < SHOWN && down != screen.pressed() {
                            if down {
                                mind::println!("[USB_HID] TOUCH UP: {:?}, {} MOVES", sent, screen.moves());
                                device.shown += 1;
                            } else {
                                mind::println!("[USB_HID] TOUCH DOWN: {:?}", sent);
                            }
                        }
                    }
                })
            } else if matches!(device.kind, Kind::Trackpad(_)) { host.reports_up_to(device.handle, device.endpoint, WELLSPRING_LONGEST, &mut keep) }
                         else { host.reports(device.handle, device.endpoint, &mut keep) };
            for (report, &n) in events.iter().zip(&lengths).take(count) {
                let report = &report[..n];
                match &mut device.kind {
                    Kind::Touch(_) => {}
                    Kind::Keyboard(keyboard) => keyboard.feed(report, now, &mut |byte| deliver(&mut decoder, byte)),
                    Kind::Trackpad(pad) => {
                        let name = (device.info.vendor, device.info.product);
                        let fingers = pad.feed(report, now, &mut |event| { let _ = mind::dev::input_key(event, event, false); });
                        if fingers { let at = pads.iter().position(|p| (p.0, p.1) == name || p.0 == 0).unwrap_or(0); pads[at] = (name.0, name.1, now); }
                        // The first packet of each length, for a trackpad whose fingers do not arrive.
                        let length = report.len() as u16;
                        if let Some(slot) = device.seen.iter_mut().find(|l| **l == 0 || **l == length).filter(|l| **l == 0) {
                            *slot = length;
                            mind::println!("[USB_HID] {:04X}:{:04X} TRACKPAD PACKET: {} BYTES, {}, {:02X?}", name.0, name.1, report.len(),
                                           if fingers { "FINGERS" } else { "NOT FINGERS" }, &report[..report.len().min(36)]);
                        }
                    }
                    Kind::Pointer(pointer) => {
                        if device.shown < SHOWN { device.shown += 1; mind::println!("[USB_HID] {:04X}:{:04X} REPORT {:02X?}", device.info.vendor, device.info.product, report); }
                        // A boot mouse still in the boot protocol: its reports start with no ID its descriptor declares.
                        let first = report.first().copied().unwrap_or(0);
                        if pointer.id != 0 && device.info.subclass == 1 && device.info.protocol == 2 && device.ids[first as usize / 64] >> (first % 64) & 1 == 0 {
                            device.misses += 1;
                            if device.misses == 2 {
                                let _ = host.control(device.handle, 0x21, 0x0B, 0, device.info.number as u16, 0); // SET_PROTOCOL boot
                                *pointer = Pointer::boot();
                                mind::println!("[USB_HID] {:04X}:{:04X} SENDS BOOT REPORTS: BOOT PROTOCOL USED", device.info.vendor, device.info.product);
                            }
                        }
                        let name = (device.info.vendor, device.info.product);
                        let quiet = pads.iter().any(|p| (p.0, p.1) == name && now.saturating_sub(p.2) <= FINGERS_HOLD_MS);
                        if !quiet { pointer.events(report, &mut |event| { let _ = mind::dev::input_key(event, event, false); }); }
                    }
                }
            }
            if let Kind::Keyboard(keyboard) = &mut device.kind { keyboard.repeat(now, &mut |byte| deliver(&mut decoder, byte)); }
            // A one-finger tap's click goes out once no touch followed it (700-BLT-0013's engine, shared with the Mac).
            if let Kind::Trackpad(pad) = &mut device.kind { pad.tick(now, &mut |event| { let _ = mind::dev::input_key(event, event, false); }); }
            // Gone (unplugged, or usb_host restarted): its keys are released and the handle forgotten.
            if let Err(error) = result { if !device.complained && !matches!(error, Error::NotFound | Error::Peer) { device.complained = true; mind::println!("[USB_HID] REPORTS: {:?}", error); } }
            if matches!(result, Err(Error::NotFound | Error::Peer)) {
                if let Kind::Keyboard(keyboard) = &mut device.kind { keyboard.release_all(&mut |byte| deliver(&mut decoder, byte)); }
                if let Kind::Touch(screen) = &mut device.kind {
                    if let Some(event) = screen.release() {
                        let sent = mind::dev::input_key(event, event, false);
                        mind::println!("[USB_HID] TOUCH UP ON DISCONNECT: {:?}, {} MOVES", sent, screen.moves());
                    }
                }
                // Taken back by usb_host, it is still there and its endpoint alone failed: the next claim has it polled again, in
                // 500 ms, or in 5 s once it failed soon after its setup more than three times in a row (000-DRV-0177).
                let there = host.release(device.handle).is_ok();
                soon = if there && now - device.since < RETRY_MS { soon.saturating_add(1) } else { 0 };
                mind::println!("[USB_HID] DEVICE GONE{}", if there { " OR ITS ENDPOINT FAILED: GIVEN BACK" } else { "" });
                claimed_at = if !there { 0 } else if soon > 3 { now + RETRY_MS } else { now };
                *entry = None;
                if matches!(result, Err(Error::Peer)) { declined_count = 0; } // a new usb_host knows none of the old handles
            }
        }
        // The lights after the keys that may have changed a lock, and on a keyboard just set up.
        show_locks(&mut host, &mut devices, decoder.locks());
        // Keyboard requests (the shell's keymap) between the polls; without a device, until the next look for one.
        let wait = if devices.iter().any(Option::is_some) { POLL_MS } else { CLAIM_MS as u32 };
        let Ok(request) = Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, wait) else { continue };
        match keyboard::decode(&request, RECEIVED_CAP) {
            Ok((request, call)) => mind::keyboard::serve("USB_HID", &mut decoder, request, call),
            Err(reason) => if request.is_call { let _ = wire::reject(reason); },
        }
    }
}
