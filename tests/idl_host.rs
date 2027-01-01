//! Host tests of generated MIND IDL bindings: tests/idl/sample.rs (generated from tests/idl/sample.wit: v0.2 types,
//! enums, bytes and capability results) with the real codec and wire modules, and a loopback in place of the kernel:
//! a client call runs the server's `decode` and reply function and returns its reply.
#![allow(dead_code)]
#[path = "../common/abi.rs"]
mod abi;
#[path = "../libmind/src/arch/mod.rs"]
mod arch;
#[path = "../libmind/src/sys.rs"]
mod sys;

mod dev {
    /// Kind of what a slot holds in the loopback: the server's receive slot holds what the last request carried.
    pub fn cap_info(slot: usize) -> (usize, usize, usize) { (crate::ipc::kind(slot), 0, 0) }
}

mod mem {
    use std::cell::RefCell;
    thread_local! {
        // Capabilities over client buffers: handle -> (address, length).
        pub static SHARED: RefCell<Vec<(usize, usize, usize)>> = RefCell::new(Vec::new());
    }
    pub struct Pages(Vec<u8>);
    // How many buffers were freed with a byte not zero in them (000-KRN-0226: a client's are wiped first).
    thread_local! { pub static DIRTY_FREED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
    // How many blocks were asked of the kernel (000-KRN-0492: a call takes up the page its thread kept).
    thread_local! { pub static MADE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
    impl Drop for Pages { fn drop(&mut self) { if self.0.iter().any(|&b| b != 0) { DIRTY_FREED.with(|d| d.set(d.get() + 1)); } } }
    impl Pages {
        pub fn into_address(mut self) -> usize { let address = self.0.as_mut_ptr() as usize; std::mem::forget(self); address }
        pub unsafe fn from_address(address: usize, bytes: usize) -> Self { Self(Vec::from_raw_parts(address as *mut u8, bytes, bytes)) }
        pub fn new(bytes: usize) -> Option<Self> { MADE.with(|m| m.set(m.get() + 1)); Some(Self(vec![0; bytes])) }
        pub fn len(&self) -> usize { self.0.len() }
        pub fn as_slice(&self) -> &[u8] { &self.0 }
        pub fn as_mut_slice(&mut self) -> &mut [u8] { &mut self.0 }
        pub fn share(&self) -> crate::sys::Result<usize> {
            let handle = 0x100 + SHARED.with(|s| s.borrow().len());
            SHARED.with(|s| s.borrow_mut().push((handle, self.0.as_ptr() as usize, self.0.len())));
            Ok(handle)
        }
    }
    /// The server's view of the buffer that came with the request (the same memory).
    pub struct Mapping { address: usize, length: usize }
    // How many times a server mapped a client's buffer (100004-KRN-0327).
    thread_local! { pub static MAPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
    impl Mapping {
        pub fn new(slot: usize) -> crate::sys::Result<Self> {
            MAPS.with(|m| m.set(m.get() + 1));
            let (address, length) = crate::ipc::memory(slot).ok_or(crate::sys::Error::Rights)?;
            Ok(Self { address, length })
        }
        pub fn len(&self) -> usize { self.length }
        pub fn as_slice(&self) -> &[u8] { unsafe { std::slice::from_raw_parts(self.address as *const u8, self.length) } }
        pub fn as_mut_slice(&mut self) -> &mut [u8] { unsafe { std::slice::from_raw_parts_mut(self.address as *mut u8, self.length) } }
    }
}

mod ipc {
    use crate::abi::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Message { pub data: [usize; 2], pub cap: usize, pub moved: bool }
    impl Message {
        pub fn new(a: usize, b: usize) -> Self { Self { data: [a, b], cap: 0, moved: false } }
        pub fn with_cap(mut self, cap: usize, _rights: u8) -> Self { self.cap = cap; self }
        pub fn with_cap_moved(mut self, cap: usize, _rights: u8) -> Self { self.cap = cap; self.moved = true; self }
    }
    #[derive(Clone, Copy, Debug)]
    pub struct Received { pub data: [usize; 2], pub sender: u64, pub badge: u16, pub cap_received: bool, pub is_call: bool, pub irq: Option<usize> }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Endpoint(pub usize);
    thread_local! {
        pub static SERVER: RefCell<Option<fn(&Received)>> = RefCell::new(None);
        pub static REPLY: RefCell<Option<Message>> = RefCell::new(None);
        // Slot -> (kind, memory) on either side of the loopback; dropped slots.
        pub static SLOTS: RefCell<HashMap<usize, (usize, Option<(usize, usize)>)>> = RefCell::new(HashMap::new());
        pub static DROPPED: RefCell<Vec<usize>> = RefCell::new(Vec::new());
        pub static WAITED: RefCell<Vec<u32>> = RefCell::new(Vec::new()); // each call's timeout (0: none)
        pub static SENDER: std::cell::Cell<u64> = const { std::cell::Cell::new(1) }; // who answers
        pub static REFUSED: std::cell::Cell<(bool, bool)> = const { std::cell::Cell::new((false, false)) }; // whether `revoke` and `drop_cap` are
    }
    pub const SERVER_SLOT: usize = 9;
    pub fn kind(slot: usize) -> usize { SLOTS.with(|s| s.borrow().get(&slot).map_or(CAP_KIND_NONE, |e| e.0)) }
    pub fn memory(slot: usize) -> Option<(usize, usize)> { SLOTS.with(|s| s.borrow().get(&slot).and_then(|e| e.1)) }
    pub fn request(data: [usize; 2], cap: Option<usize>) -> Received {
        SLOTS.with(|s| { let mut s = s.borrow_mut(); s.remove(&SERVER_SLOT); if let Some(kind) = cap { s.insert(SERVER_SLOT, (kind, None)); } });
        Received { data, sender: 2, badge: 0, cap_received: cap.is_some(), is_call: true, irq: None }
    }
    impl Endpoint {
        pub fn call_timeout(&self, message: &Message, receive: usize, ms: u32) -> crate::sys::Result<Received> {
            WAITED.with(|w| w.borrow_mut().push(ms));
            self.call(message, receive)
        }
        pub fn call(&self, message: &Message, receive: usize) -> crate::sys::Result<Received> {
            let shared = crate::mem::SHARED.with(|s| s.borrow().iter().find(|e| e.0 == message.cap).map(|e| (e.1, e.2)));
            let request = request(message.data, (message.cap != 0).then_some(if shared.is_some() { CAP_KIND_MEMORY } else { CAP_KIND_ENDPOINT }));
            if let Some(memory) = shared { SLOTS.with(|s| s.borrow_mut().get_mut(&SERVER_SLOT).unwrap().1 = Some(memory)); }
            let server = SERVER.with(|s| s.borrow().expect("a server"));
            server(&request);
            let reply = REPLY.with(|r| r.borrow_mut().take()).expect("the server replied");
            let received = reply.cap != 0 && receive != 0;
            if received { SLOTS.with(|s| s.borrow_mut().insert(receive, (CAP_KIND_ENDPOINT, None))); }
            Ok(Received { data: reply.data, sender: SENDER.with(|s| s.get()), badge: 0, cap_received: received, is_call: false, irq: None })
        }
    }
    pub fn reply(message: &Message) -> crate::sys::Result<()> { REPLY.with(|r| *r.borrow_mut() = Some(*message)); Ok(()) }
    pub fn save_reply() -> crate::sys::Result<usize> { Ok(30) }
    pub fn reply_saved(_slot: usize, message: &Message) -> crate::sys::Result<()> { reply(message) }
    pub fn drop_cap(slot: usize) -> crate::sys::Result<()> {
        if REFUSED.with(|r| r.get().1) { return Err(crate::sys::Error::Invalid); }
        DROPPED.with(|d| d.borrow_mut().push(slot)); SLOTS.with(|s| s.borrow_mut().remove(&slot)); Ok(())
    }
    pub fn revoke(_slot: usize) -> crate::sys::Result<usize> { if REFUSED.with(|r| r.get().0) { Err(crate::sys::Error::Invalid) } else { Ok(1) } }
}

mod idl {
    #[path = "../../libmind/src/idl/battery.rs"]
    pub mod battery;
    #[path = "../../libmind/src/idl/codec.rs"]
    pub mod codec;
    #[path = "../../libmind/src/idl/wire.rs"]
    pub mod wire;
    #[path = "../../tests/idl/sample.rs"]
    pub mod sample;
    #[path = "../../libmind/src/idl/update.rs"]
    pub mod update;
    #[path = "../../libmind/src/idl/video.rs"]
    pub mod video;
    #[path = "../../tests/idl/video_1_0.rs"]
    pub mod video_1_0;
    #[path = "../../libmind/src/idl/loader.rs"]
    pub mod loader;
}

use idl::codec::{Text, Wire, Writer};
use idl::sample::{self, Entry, Error as E, Kind, Pair, Request};
use idl::wire::{self, Reject};

fn entry(name: &str, size: u64, hidden: bool, kind: Kind) -> Entry { Entry { name: Text::new(name).unwrap(), size, hidden, kind } }

fn entries() -> [Entry; 3] {
    [entry("kernel.elf", 123_456, false, Kind::File), entry("EFI", 0, false, Kind::Directory), entry("Документы", 7, true, Kind::Directory)]
}

// The endpoint capability `open` hands out.
const HANDED: usize = 0x42;

fn server(request: &ipc::Received) {
    let mut scratch = [0u8; sample::REQUEST_MAX];
    let _ = match sample::decode(request, ipc::SERVER_SLOT, &mut scratch) {
        Ok((Request::Ping { x, flag }, call)) => sample::reply_ping(call, x + flag as u32),
        Ok((Request::Find { dir, name }, call)) => sample::reply_find(call, if name.as_str() == "Документы" { Ok(dir * 10) } else { Err(E::NotFound) }),
        Ok((Request::List { start }, call)) => sample::reply_list(call, &entries()[(start as usize).min(3)..]),
        Ok((Request::Put { items, note }, call)) => {
            let sum = items.as_slice().iter().map(|&i| i as u32).sum::<u32>() + note.iter().map(|&b| b as u32).sum::<u32>();
            sample::reply_put(call, if sum == 0 { Err(E::TooBig) } else { Ok(()) })
        }
        Ok((Request::Info { of }, call)) => sample::reply_info(call, &Pair { tag: of as u8, entry: entries()[2] }),
        Ok((Request::Mode { k }, call)) => sample::reply_mode(call, (k != Kind::Device).then_some(if k == Kind::File { Kind::Directory } else { Kind::File })),
        Ok((Request::Fetch { length }, call)) => {
            let data: Vec<u8> = (0..length as u8).collect();
            sample::reply_fetch(call, if length > 64 { Err(E::TooBig) } else { Ok(&data) })
        }
        Ok((Request::Open { id }, call)) => sample::reply_open(call, if id == 1 { Ok(HANDED) } else { Err(E::Exists) }),
        Ok((Request::Sys { k, fail }, call)) => sample::reply_sys(call, if fail { Err(sys::Error::Rights) } else { Ok(k) }),
        Err(reason) => wire::reject(reason),
    };
}

// 351-UPD-0035: the updater's `kept`, answering as many releases as KEPT says, each with a CID's 36 bytes as its root.
thread_local! { static KEPT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

fn kept_release(n: usize) -> idl::update::KeptRelease {
    let root: Vec<u8> = [0x01, 0x70, 0x12, 0x20].into_iter().chain((0..32).map(|i| (i * 7 + n) as u8)).collect();
    idl::update::KeptRelease { version: 9 - n as u64, pin: 100 + n as u32, root: idl::codec::List::from_slice(&root).unwrap(), bytes: (n as u64) << 33 | 5 }
}

fn updater(request: &ipc::Received) {
    use idl::update;
    let mut scratch = [0u8; update::REQUEST_MAX];
    let _ = match update::decode(request, ipc::SERVER_SLOT, &mut scratch) {
        Ok((update::Request::Kept, call)) => update::reply_kept(call, &(0..KEPT.with(|k| k.get())).map(kept_release).collect::<Vec<_>>()),
        Ok(_) => unreachable!("only kept is asked"),
        Err(reason) => wire::reject(reason),
    };
}

// 100004-KRN-0327: the updater's `check`, a buffer call with no input, answering an offer or, when CHECK_FAILS, an error.
thread_local! { static CHECK_FAILS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

fn offer() -> idl::update::Offer { idl::update::Offer { channel: Text::new("stable").unwrap(), version: 7, minimum: 3, expires: Text::new("2027-01-01").unwrap(), running: 6 } }

fn checker(request: &ipc::Received) {
    use idl::update;
    let (mut scratch, offer) = ([0u8; update::REQUEST_MAX], offer());
    let _ = match update::decode(request, ipc::SERVER_SLOT, &mut scratch) {
        Ok((update::Request::Check, call)) => update::reply_check(call, if CHECK_FAILS.with(|f| f.get()) { Err(update::Error::NoSource) } else { Ok(&offer) }),
        Ok(_) => unreachable!("only check is asked"),
        Err(reason) => wire::reject(reason),
    };
}

// The same `check` deferred, answered after the receive slot took a request with no capability (as wlan's scans).
fn deferring_checker(request: &ipc::Received) {
    use idl::update;
    let mut scratch = [0u8; update::REQUEST_MAX];
    let Ok((update::Request::Check, mut call)) = update::decode(request, ipc::SERVER_SLOT, &mut scratch) else { unreachable!("only check is asked") };
    call.defer().unwrap();
    let _ = ipc::request([0, 0], None);
    let _ = update::reply_check(call, Ok(&offer()));
}

fn serve(f: fn(&ipc::Received)) -> ipc::Endpoint { ipc::SERVER.with(|s| *s.borrow_mut() = Some(f)); ipc::Endpoint(3) }

#[test]
fn word_calls_with_enums_options_and_system_errors() {
    let endpoint = serve(server);
    assert_eq!(sample::ping(endpoint, 41, true), Ok(42));
    assert_eq!(sample::mode(endpoint, Kind::File), Ok(Some(Kind::Directory)));
    assert_eq!(sample::mode(endpoint, Kind::Device), Ok(None));
    assert_eq!(sample::sys(endpoint, Kind::Device, false), Ok(Kind::Device));
    assert_eq!(sample::sys(endpoint, Kind::File, true), Err(sys::Error::Rights));
    // A timeout for the calls in `with_timeout` only (211-APP-0044: wm asking a shell that may be busy).
    ipc::WAITED.with(|w| w.borrow_mut().clear());
    assert_eq!(wire::with_timeout(2000, || sample::ping(endpoint, 1, false)), Ok(1));
    assert_eq!(sample::ping(endpoint, 1, false), Ok(1));
    assert_eq!(ipc::WAITED.with(|w| w.borrow().clone()), [2000, 0]);
}

#[test]
fn a_threads_timeout_and_answer_are_its_own() {
    // 000-LNK-0069: `link` asks the shell with a limit of a minute on one thread and serves its cable on the other.
    // Both are registered: the first thread's place is every other test's in this process, which this limit would reach.
    let endpoint = serve(server);
    let here = 0usize;
    let at = std::ptr::addr_of!(here) as usize;
    let first = sys::register_stack(at - 64 * 1024, at + 4096, 16 as *mut abi::SyscallMailbox).unwrap();
    ipc::WAITED.with(|w| w.borrow_mut().clear());
    assert_eq!(sample::ping(endpoint, 1, false), Ok(1));
    assert_eq!(wire::replied_by(), 1);
    wire::with_timeout(60_000, || {
        std::thread::spawn(|| {
            // As `mind::thread::spawn` registers a thread's stack: this one's lies around the frame's address.
            let here = 0usize;
            let at = std::ptr::addr_of!(here) as usize;
            let place = sys::register_stack(at - 64 * 1024, at + 4096, 16 as *mut abi::SyscallMailbox).unwrap();
            assert_eq!(sys::thread_index(), place + 1);
            assert_eq!(wire::replied_by(), 0, "no answer of its own yet");
            let endpoint = serve(server);
            assert_eq!(sample::ping(endpoint, 1, false), Ok(1));
            assert_eq!(wire::with_timeout(100, || sample::ping(endpoint, 1, false)), Ok(1));
            assert_eq!(ipc::WAITED.with(|w| w.borrow().clone()), [0, 100], "not the other thread's minute");
            assert_eq!(wire::replied_by(), 1);
            sys::unregister_stack(place);
        }).join().unwrap();
        assert_eq!(sys::thread_index(), first + 1);
        assert_eq!(sample::ping(endpoint, 1, false), Ok(1));
    });
    assert_eq!(ipc::WAITED.with(|w| w.borrow().clone()), [0, 60_000], "nor this one's lost to the other's");
    sys::unregister_stack(first);
}

#[test]
fn strings_records_lists_and_enum_errors() {
    let endpoint = serve(server);
    assert_eq!(sample::find(endpoint, 4, "Документы"), Ok(Ok(40)));
    assert_eq!(sample::find(endpoint, 4, "nope"), Ok(Err(E::NotFound)));
    assert_eq!(sample::find(endpoint, 4, &"x".repeat(65)), Err(sys::Error::Invalid), "over the declared limit");
    let list = sample::list(endpoint, 0).unwrap();
    assert_eq!(list.as_slice().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["kernel.elf", "EFI", "Документы"]);
    assert_eq!(list.as_slice()[2].kind, Kind::Directory);
    assert!(list.as_slice()[2].hidden);
    let pair = sample::info(endpoint, Kind::Device).unwrap();
    assert_eq!((pair.tag, pair.entry.name.as_str()), (2, "Документы"));
}

#[test]
fn the_updaters_kept_releases() {
    // update.wit 1.5 `kept`: none, two, and the most a reply holds, each record whole, a root's 36 bytes and a size past 32 bits.
    let endpoint = serve(updater);
    for count in [0, 2, 8] {
        KEPT.with(|k| k.set(count));
        let kept = idl::update::kept(endpoint).unwrap();
        assert_eq!(kept.as_slice(), &(0..count).map(kept_release).collect::<Vec<_>>()[..], "{count} releases");
    }
    // A ninth does not fit the list the interface declares: the server cannot send it, and the client gets no list.
    KEPT.with(|k| k.set(9));
    assert!(idl::update::kept(endpoint).is_err());
}

#[test]
fn bytes_in_both_directions() {
    let endpoint = serve(server);
    assert_eq!(sample::put(endpoint, &[1, 2, 3], b"note"), Ok(Ok(())));
    assert_eq!(sample::put(endpoint, &[], b""), Ok(Err(E::TooBig)));
    assert_eq!(sample::put(endpoint, &[1], &[0u8; 11]), Err(sys::Error::Invalid), "more bytes than declared");
    let mut out = [0u8; 64];
    assert_eq!(sample::fetch(endpoint, 5, &mut out), Ok(Ok(5)));
    assert_eq!(&out[..5], &[0, 1, 2, 3, 4]);
    assert_eq!(sample::fetch(endpoint, 65, &mut out), Ok(Err(E::TooBig)));
    let mut small = [0u8; 4];
    assert_eq!(sample::fetch(endpoint, 5, &mut small), Err(sys::Error::Invalid), "the reply does not fit the caller's slice");
}

#[test]
fn a_clients_buffer_is_wiped_before_it_is_freed() {
    // 000-KRN-0226: what a call carried, both ways, is zeroed before the buffer goes: a request's bytes, a reply's bytes,
    // and a reply refused as malformed.
    let endpoint = serve(server);
    let dirty = || mem::DIRTY_FREED.with(|d| d.get());
    let before = dirty();
    assert_eq!(sample::put(endpoint, &[1, 2, 3], b"secret"), Ok(Ok(())));
    let mut out = [0u8; 64];
    assert_eq!(sample::fetch(endpoint, 40, &mut out), Ok(Ok(40)));
    let mut small = [0u8; 4];
    assert_eq!(sample::fetch(endpoint, 5, &mut small), Err(sys::Error::Invalid));
    assert_eq!(sample::find(endpoint, 4, "Документы"), Ok(Ok(40)));
    assert_eq!(dirty(), before, "a client's buffer was freed with bytes left in it");
    // The stand-in's count works: a buffer freed unwiped is counted.
    let mut plain = mem::Pages::new(16).unwrap();
    plain.as_mut_slice()[3] = 7;
    drop(plain);
    assert_eq!(dirty(), before + 1);
}

// Runs `test` in a thread registered as `mind::thread::spawn` registers one, with a place of its own among the kept pages. Its
// answers come from nobody (0), so that the place is left as `a_threads_timeout_and_answer_are_its_own` needs to find it.
fn in_a_thread_of_its_own(test: impl FnOnce() + Send + 'static) {
    std::thread::spawn(|| {
        let here = 0usize;
        let at = std::ptr::addr_of!(here) as usize;
        let place = sys::register_stack(at - 64 * 1024, at + 4096, 16 as *mut abi::SyscallMailbox).unwrap();
        ipc::SENDER.with(|s| s.set(0));
        test();
        sys::unregister_stack(place);
    }).join().unwrap();
}

#[test]
fn a_thread_keeps_one_wiped_page_for_its_next_call() {
    in_a_thread_of_its_own(|| {
        let made = || mem::MADE.with(|m| m.get());
        let page = |bytes| { let page = wire::buffer(bytes).unwrap(); assert!(page.as_slice().iter().all(|&b| b == 0), "the page came with bytes in it"); page };
        drop(page(4096)); // the page kept by an earlier thread of this place, if any
        let before = made();
        let address = page(4096).as_slice().as_ptr();
        // The whole page is wiped as the call ends, past what the request and the reply used, and the next call has it.
        let mut held = page(4096);
        assert_eq!(held.as_slice().as_ptr(), address);
        held.as_mut_slice().fill(0xA5);
        drop(held);
        assert!(unsafe { std::slice::from_raw_parts(address, 4096) }.iter().all(|&b| b == 0), "wiped before the next call, not by it");
        assert_eq!(made(), before, "one page serves them all");
        // Two at once are two pages; one of them is kept, the other freed, wiped as well.
        let dirty = mem::DIRTY_FREED.with(|d| d.get());
        let (mut first, mut second) = (page(4096), page(4096));
        assert_ne!(first.as_slice().as_ptr(), second.as_slice().as_ptr());
        first.as_mut_slice()[4095] = 1; second.as_mut_slice()[4095] = 1;
        drop(first); drop(second);
        assert_eq!((made(), mem::DIRTY_FREED.with(|d| d.get())), (before + 1, dirty));
        // A larger buffer is made and freed, and leaves the kept page alone.
        drop(page(8192)); drop(page(4096));
        assert_eq!(made(), before + 2);
    });
}

#[test]
fn a_page_the_server_may_still_reach_is_not_kept() {
    in_a_thread_of_its_own(|| {
        let made = || mem::MADE.with(|m| m.get());
        let endpoint = serve(server);
        let call = || assert_eq!(sample::put(endpoint, &[1, 2, 3], b"secret"), Ok(Ok(())));
        call();
        let before = made();
        call();
        assert_eq!(made(), before, "the page of the call before");
        for refused in [(true, false), (false, true), (true, true)] {
            ipc::REFUSED.with(|r| r.set(refused));
            call(); // with the kept page, which is not kept again
            ipc::REFUSED.with(|r| r.set((false, false)));
            let before = made();
            call();
            assert_eq!(made(), before + 1, "a page of its own after {refused:?}");
            call();
            assert_eq!(made(), before + 1, "kept again");
        }
    });
}

#[test]
fn threads_do_not_share_a_kept_page() {
    in_a_thread_of_its_own(|| {
        drop(wire::buffer(4096).unwrap());
        let mine = wire::buffer(4096).unwrap().as_slice().as_ptr() as usize;
        in_a_thread_of_its_own(move || {
            let theirs = wire::buffer(4096).unwrap();
            assert_ne!(theirs.as_slice().as_ptr() as usize, mine);
        });
        assert_eq!(wire::buffer(4096).unwrap().as_slice().as_ptr() as usize, mine);
    });
}

#[test]
fn capability_results() {
    let endpoint = serve(server);
    assert_eq!(sample::open(endpoint, 1, 11), Ok(Ok(())));
    assert_eq!(ipc::kind(11), abi::CAP_KIND_ENDPOINT, "the capability landed in the receive slot");
    assert_eq!(sample::open(endpoint, 2, 12), Ok(Err(E::Exists)));
    assert_eq!(ipc::kind(12), abi::CAP_KIND_NONE);
    // A server that sends a capability with an error: the client drops it.
    let endpoint = serve(|_| { let _ = ipc::reply(&ipc::Message::new(wire::STATUS_ERROR, 1).with_cap(HANDED, 0xFF)); });
    assert_eq!(sample::open(endpoint, 1, 13), Ok(Err(E::Exists)));
    assert!(ipc::DROPPED.with(|d| d.borrow().contains(&13)));
    // Success without a capability is malformed.
    let endpoint = serve(|_| { let _ = ipc::reply(&ipc::Message::new(0, 0)); });
    assert_eq!(sample::open(endpoint, 1, 14), Err(sys::Error::Invalid));
}

#[test]
fn clients_reject_malformed_replies() {
    // An error case the interface does not define, a system error code in place of a case, an unknown enum value.
    let endpoint = serve(|_| { let _ = ipc::reply(&ipc::Message::new(wire::STATUS_ERROR, 9)); });
    assert_eq!(sample::find(endpoint, 1, "a"), Err(sys::Error::Invalid));
    let endpoint = serve(|_| { let _ = ipc::reply(&ipc::Message::new(wire::STATUS_ERROR, abi::ERR_NO_MEMORY)); });
    assert_eq!(sample::find(endpoint, 1, "a"), Err(sys::Error::NoMemory));
    let endpoint = serve(|_| { let _ = ipc::reply(&ipc::Message::new(7 << 16, 0)); });
    assert_eq!(sample::mode(endpoint, Kind::File), Err(sys::Error::Invalid));
    // A reply that claims more bytes than declared.
    let endpoint = serve(|_| { let _ = ipc::reply(&ipc::Message::new(5000 << 16, 0)); });
    assert_eq!(sample::list(endpoint, 0).map(|l| l.len()), Err(sys::Error::Invalid));
}

#[test]
fn servers_reject_malformed_requests() {
    let mut scratch = [0u8; sample::REQUEST_MAX];
    // An unknown enum value in a word call; a buffer call without its buffer; an unknown method.
    let request = ipc::request([6 | 2 << 8 | 7 << 16, 0], None);
    assert_eq!(sample::decode(&request, ipc::SERVER_SLOT, &mut scratch).err(), Some(Reject::Invalid));
    let request = ipc::request([2 | 2 << 8, 0], None);
    assert_eq!(sample::decode(&request, ipc::SERVER_SLOT, &mut scratch).err(), Some(Reject::Invalid));
    let request = ipc::request([99 | 2 << 8, 0], None);
    assert_eq!(sample::decode(&request, ipc::SERVER_SLOT, &mut scratch).err(), Some(Reject::Invalid));
    let request = ipc::request([1 | 1 << 8, 0], None);
    assert_eq!(sample::decode(&request, ipc::SERVER_SLOT, &mut scratch).err(), Some(Reject::Version));
    // Buffer payloads: an enum out of range, bytes longer than declared, trailing bytes.
    let check = |payload: &[u8], method: usize| {
        let mut buffer = mem::Pages::new(4096).unwrap();
        buffer.as_mut_slice()[..payload.len()].copy_from_slice(payload);
        let handle = buffer.share().unwrap();
        let memory = mem::SHARED.with(|s| s.borrow().iter().find(|e| e.0 == handle).map(|e| (e.1, e.2)));
        let request = ipc::request([method | 2 << 8 | payload.len() << 16, 0], Some(abi::CAP_KIND_MEMORY));
        ipc::SLOTS.with(|s| s.borrow_mut().get_mut(&ipc::SERVER_SLOT).unwrap().1 = memory);
        let mut scratch = [0u8; sample::REQUEST_MAX];
        sample::decode(&request, ipc::SERVER_SLOT, &mut scratch).map(|(request, _)| format!("{request:?}"))
    };
    assert_eq!(check(&[1], 5), Ok("Info { of: Directory }".to_string()));
    assert_eq!(check(&[3], 5), Err(Reject::Invalid), "kind 3 does not exist");
    let mut put = vec![1, 0, 7, 0, 2, 0, b'h', b'i'];
    assert_eq!(check(&put, 4), Ok("Put { items: [7], note: [104, 105] }".to_string()));
    put.push(0);
    assert_eq!(check(&put, 4), Err(Reject::Invalid), "trailing bytes");
    let mut long = vec![0, 0, 11, 0];
    long.extend([0u8; 11]);
    assert_eq!(check(&long, 4), Err(Reject::Invalid), "bytes<10> holds at most 10 bytes");
    // The encodings: bytes<N> as list<u8, N>, an enum as one byte.
    let mut out = [0u8; 16];
    let mut w = Writer::new(&mut out);
    idl::codec::encode_bytes::<4>(b"ab", &mut w).unwrap();
    Kind::Device.encode(&mut w).unwrap();
    let n = w.len();
    assert_eq!(&out[..n], &[2, 0, b'a', b'b', 2]);
    assert!(idl::codec::encode_bytes::<1>(b"ab", &mut Writer::new(&mut out)).is_none());
}

// 158-DRV-0083: video.wit 1.1 beside 1.0 (tests/idl/video_1_0.rs, the bindings 1.0 had). A 1.1 gateway serves a 1.0
// program's calls, whose wire did not change; a 1.0 gateway rejects 1.1's `modes` and `opened` as invalid.
fn video_mode(width: u16, height: u16, rate: u8) -> idl::video::Mode {
    idl::video::Mode { encoding: idl::video::Encoding::Yuy2, width, height, rate, interval: 10_000_000 / rate as u32, offered: true }
}

fn video_gateway_1_1(request: &ipc::Received) {
    use idl::video::{self, Request};
    let _ = match video::decode(request, ipc::SERVER_SLOT) {
        Ok((Request::Cameras, call)) => video::reply_cameras(call, &[video::Camera { name: Text::new("GDZS-DC004-EFVT-V").unwrap(), width: 640, height: 480, rate: 25, synthetic: false }]),
        Ok((Request::Open { camera, width, height, rate }, call)) => video::reply_open(call, if (camera, width, height, rate) == (0, 320, 240, 30) { Ok(()) } else { Err(video::Error::Busy) }),
        Ok((Request::Close, call)) => video::reply_close(call, Ok(())),
        Ok((Request::Frame, call)) => video::reply_frame(call, Ok(&video::Frame { sequence: 7, timestamp_us: 99, width: 320, height: 240, bytes: 307_200 })),
        Ok((Request::Modes { camera }, call)) => {
            let modes = [video_mode(640, 480, 25), video_mode(320, 240, 30)];
            video::reply_modes(call, if camera == 0 { Ok(&modes) } else { Err(video::Error::NotFound) })
        }
        Ok((Request::Opened, call)) => video::reply_opened(call, Ok(&video::Opened { camera: 0, index: 1, mode: video_mode(320, 240, 30), scaled: false })),
        Ok((Request::Read { .. }, _)) => unreachable!("no read is asked"),
        Ok((Request::Follow { .. }, _)) => unreachable!("no follow is asked"),
        Err(reason) => wire::reject(reason),
    };
}

fn video_gateway_1_0(request: &ipc::Received) {
    use idl::video_1_0::{self as video, Request};
    let _ = match video::decode(request, ipc::SERVER_SLOT) {
        Ok((Request::Cameras, call)) => video::reply_cameras(call, &[]),
        Ok((_, call)) => video::reply_close(call, Ok(())),
        Err(reason) => wire::reject(reason),
    };
}

#[test]
fn a_video_1_0_program_works_with_a_1_1_gateway() {
    use idl::video_1_0 as old;
    let endpoint = serve(video_gateway_1_1);
    let cameras = old::cameras(endpoint).unwrap();
    assert_eq!((cameras.len(), cameras.as_slice()[0].name.as_str(), cameras.as_slice()[0].rate), (1, "GDZS-DC004-EFVT-V", 25));
    assert_eq!(old::open(endpoint, 0, 320, 240, 30), Ok(Ok(())));
    assert_eq!(old::open(endpoint, 0, 640, 480, 30), Ok(Err(old::Error::Busy)));
    assert_eq!(old::frame(endpoint).unwrap().unwrap().sequence, 7);
    assert_eq!(old::close(endpoint), Ok(Ok(())));
    assert_eq!((old::VERSION, idl::video::VERSION), ((1, 0, 0), (1, 3, 0)), "the same major version: the same wire for 1.0's calls (1.3, 205-DRV-0166, adds `follow`)");
}

#[test]
fn video_1_1_lists_the_modes_and_the_one_open_and_a_1_0_gateway_refuses_them() {
    use idl::video;
    let endpoint = serve(video_gateway_1_1);
    let modes = video::modes(endpoint, 0).unwrap().unwrap();
    assert_eq!(modes.as_slice(), &[video_mode(640, 480, 25), video_mode(320, 240, 30)]);
    assert_eq!(video::modes(endpoint, 3).unwrap().unwrap_err(), video::Error::NotFound);
    let opened = video::opened(endpoint).unwrap().unwrap();
    assert_eq!((opened.index, opened.mode, opened.scaled), (1, modes.as_slice()[1], false));
    let endpoint = serve(video_gateway_1_0);
    assert_eq!(video::modes(endpoint, 0).map(|_| ()), Err(sys::Error::Invalid), "1.0 has no method 6");
    assert_eq!(video::opened(endpoint).map(|_| ()), Err(sys::Error::Invalid), "nor 7");
    assert_eq!(video::cameras(endpoint).map(|c| c.len()), Ok(0), "1.0's own calls still answered");
}

#[test]
fn a_call_with_no_input_maps_the_clients_buffer_only_for_a_reply_that_writes_into_it() {
    // 100004-KRN-0327: an error, `empty` or `none` goes in the reply's words, with no map and unmap of the client's page.
    let endpoint = serve(checker);
    let maps = || mem::MAPS.with(|m| m.get());
    CHECK_FAILS.with(|f| f.set(true));
    let before = maps();
    assert_eq!(idl::update::check(endpoint).unwrap().err(), Some(idl::update::Error::NoSource));
    assert_eq!(maps(), before, "an error answered unmapped");
    CHECK_FAILS.with(|f| f.set(false));
    let offer = idl::update::check(endpoint).unwrap().unwrap();
    assert_eq!((offer.channel.as_str(), offer.version, offer.minimum, offer.expires.as_str(), offer.running), ("stable", 7, 3, "2027-01-01", 6));
    assert_eq!(maps(), before + 1, "an offer written into the mapped buffer");
    // A request with input is still copied out of the mapped buffer before it is decoded (MC-2.11).
    let before = maps();
    assert_eq!(sample::put(serve(server), &[1, 2, 3], b"note"), Ok(Ok(())));
    assert_eq!(maps(), before + 1);
    // A deferred call maps its buffer as it is deferred: the slot it came in holds another request's when it is answered.
    let offer = idl::update::check(serve(deferring_checker)).unwrap().unwrap();
    assert_eq!((offer.channel.as_str(), offer.version), ("stable", 7), "answered into the deferred call's own buffer");
}

fn loader_2_1_server(request: &ipc::Received) {
    use idl::loader;
    let _ = match loader::decode(request, ipc::SERVER_SLOT) {
        Ok((loader::Request::InspectMoreRequests { name }, call)) => {
            let reply = if name.as_str() == "panelgrid" { Ok(1) } else { Err(loader::Error::NotFound) };
            loader::reply_inspect_more_requests(call, reply)
        }
        Ok((loader::Request::BeginHelper { helper, args, memory_mib }, call)) => {
            let reply = if helper.as_str() == "worker.elf" && args.as_str() == "--ping" && memory_mib == 24 {
                Ok(77)
            } else {
                Err(loader::Error::Rights)
            };
            loader::reply_begin_helper(call, reply)
        }
        Ok((loader::Request::LimitCpu { session, budget_us, period_us }, call)) => {
            let reply = if session == 77 && budget_us <= period_us && period_us >= 10_000 { Ok(()) } else { Err(loader::Error::Invalid) };
            loader::reply_limit_cpu(call, reply)
        }
        Ok((loader::Request::ProgramOf { pid }, call)) => {
            loader::reply_program_of(call, if pid == 42 { Ok("pkghelp/worker") } else { Err(loader::Error::NotFound) })
        }
        // 2.1 (000-LNK-0064): the session's program under linuxrt, refused for a session it does not know.
        Ok((loader::Request::Linux { session, list_capabilities }, call)) => {
            loader::reply_linux(call, match (session, list_capabilities) { (77, _) => Ok(()), _ => Err(loader::Error::NotFound) })
        }
        Ok((loader::Request::List, call)) => loader::reply_list(call, &programs(128)),
        Ok((loader::Request::ListAfter { name, size }, call)) => {
            let past = (name.as_str(), size) == ("p63", 63);
            loader::reply_list_after(call, &programs(if past { 0 } else { 64 }))
        }
        Ok((_, _)) => wire::reject(Reject::Invalid),
        Err(reason) => wire::reject(reason),
    };
}

// Programs p0, p1, … with each `note` in turn, and a word where it is `read` (loader.wit 2.0, 000-KRN-0433).
fn programs(count: u64) -> Vec<idl::loader::Program> {
    use idl::loader::{Note, Program};
    let notes = [Note::Unread, Note::Read, Note::None];
    (0..count).map(|i| {
        let note = notes[i as usize % 3];
        Program { name: Text::new(&format!("p{i}")).unwrap(), size: i, service: i % 2 == 1, note, requests: if note == Note::Read { !(i as u32) } else { 0 } }
    }).collect()
}

#[test]
fn loader_2_0_lists_every_program_with_its_note_and_word() {
    use idl::loader;
    let endpoint = serve(loader_2_1_server);
    // The longest answers: 128 entries, and a page of 64.
    assert_eq!(loader::list(endpoint).unwrap().as_slice(), &programs(128)[..]);
    assert_eq!(loader::list_after(endpoint, "", 0).unwrap().as_slice(), &programs(64)[..]);
    assert!(loader::list_after(endpoint, "p63", 63).unwrap().is_empty());
}

#[test]
fn loader_2_1_encodes_and_decodes_more_requests_package_helper_sessions_cpu_limits_program_identities_and_linux() {
    use idl::loader;
    assert_eq!(loader::VERSION, (2, 1, 0));
    let endpoint = serve(loader_2_1_server);
    assert_eq!(loader::inspect_more_requests(endpoint, "panelgrid"), Ok(Ok(1)));
    assert_eq!(loader::inspect_more_requests(endpoint, "missing"), Ok(Err(loader::Error::NotFound)));
    assert_eq!(loader::begin_helper(endpoint, "worker.elf", "--ping", 24), Ok(Ok(77)));
    assert_eq!(loader::begin_helper(endpoint, "unlisted.elf", "", 0), Ok(Err(loader::Error::Rights)));
    assert_eq!(loader::limit_cpu(endpoint, 77, 25_000, 100_000), Ok(Ok(())));
    assert_eq!(loader::limit_cpu(endpoint, 77, 50_000, 5_000), Ok(Err(loader::Error::Invalid)));
    assert_eq!(loader::program_of(endpoint, 42).unwrap().unwrap().as_str(), "pkghelp/worker");
    assert_eq!(loader::program_of(endpoint, 99), Ok(Err(loader::Error::NotFound)));
    assert_eq!(loader::linux(endpoint, 77, true), Ok(Ok(())));
    assert_eq!(loader::linux(endpoint, 78, false), Ok(Err(loader::Error::NotFound)));
}

#[path = "../libmind/src/battery.rs"]
mod sbs;
use idl::battery as api;
#[path = "../battery/src/smart_sample.rs"]
mod smart_sample;

#[test]
fn smart_sample_does_not_turn_the_gauges_discharge_bit_into_a_supply_sensor() {
    use api::Supply::*;
    let read = |r| smart_sample::sample(true, Ok(r), 1000, 1200).unwrap();
    let mut r = sbs::Reading { percent: 45, current: 1400, ..Default::default() };
    assert!(r.state().on_ac);
    assert_eq!(read(r).supply, Unknown);
    assert_eq!(read(r).filling, api::Filling::Yes);
    r.status = 0x40;
    assert!(!r.state().on_ac);
    assert_eq!(read(r).supply, Unknown);
    assert_eq!(read(r).filling, api::Filling::No);
    r.ac = Some(true);
    assert_eq!(read(r).supply, External);
    r.charger = Some(0x10);
    assert_eq!(read(r).supply, Battery);
    r.ac = Some(false);
    r.charger = Some(0x8010);
    assert_eq!(read(r).supply, External);
    r.charger = None;
    assert_eq!(read(r).supply, Battery);
}

#[test]
fn smart_sample_uses_the_poll_time_and_rejects_invalid_raw_charge() {
    use api::Error::*;
    let r = sbs::Reading { percent: 100, millivolts: 12200, ..Default::default() };
    let sample = smart_sample::sample;
    let first = sample(true, Ok(r), 100, 100).unwrap();
    assert_eq!((first.sampled_ms, first.millivolts, first.percent), (100, 12200, 100));
    assert_eq!(sample(true, Ok(r), 100, 10099), Ok(first));
    assert_eq!(sample(true, Ok(r), 100, 10100), Err(Unavailable));
    assert_eq!(sample(true, Ok(r), 100, 99), Err(Unavailable));
    assert_eq!(sample(true, Ok(r), 5100, 5100).unwrap().sampled_ms, 5100);
    assert_eq!(sample(false, Ok(r), 0, 0), Err(NoBattery));
    assert_eq!(sample(true, Err(sbs::SmbusError::Controller), 0, 0), Err(Unavailable));
    for percent in [101, 256, u16::MAX] {
        let bad = sbs::Reading { percent, ..r };
        assert_eq!(bad.state().percent, 100);
        assert_eq!(sample(true, Ok(bad), 0, 0), Err(Unavailable));
    }
}
