#![no_std]
#![no_main]
// lend (205-APP-0195): memory lent between two programs, end to end. The owner shares pages, starts its borrower with
// its endpoint, lends the pages read-only, writes while they are lent, takes them back, lends them again and ends. The
// borrower says at each step what its range reads, the owner's end included.
extern crate alloc;

mod lease;

use lease::*;
use mind::abi::{BootInfo, CAP_GRANT, CAP_READ, CAP_WRITE, ERR_TIMEOUT, SLOT_INIT};
use mind::idl::loader;
use mind::ipc::{self, Endpoint, Message, Received};
use mind::mem::{Mapping, Pages};
use mind::time::uptime_ms;
use mind::Error;

mind::request!(REQUEST_CONSOLE);

// Where a capability that comes with a message lands: slot 21 is no program's (the shell's broker client only).
const RECEIVE: usize = 21;

mind::entry!(main);

fn main(_info: &'static BootInfo) {
    mind::about!(USAGE);
    match role(mind::process::args_str()) {
        Ok(Role::Owner { hold_s }) => owner(hold_s),
        Ok(Role::Borrower) => borrower(),
        Err(error) => { mind::println!("{}", error); mind::process::exit_with(2) }
    }
}

fn fail(what: &str, error: impl core::fmt::Debug) -> ! {
    mind::println!("[LEND] {}: {:?}", what, error);
    mind::process::exit_with(1)
}

// The borrower: this program again, with the owner's endpoint in SLOT_INIT and `--borrow` for its arguments.
fn start_borrower(endpoint: Endpoint) -> Result<u64, Error> {
    let to = |error: loader::Error| Error::Other(error as usize);
    let session = loader::begin(Endpoint::LOADER, "lend", "--borrow")?.map_err(to)?;
    let copy = ipc::mint(endpoint.0, CAP_WRITE | CAP_GRANT, 0, 0);
    let lent = copy.and_then(|copy| { let lent = loader::grant(Endpoint::LOADER, session, SLOT_INIT as u8, copy); let _ = ipc::drop_cap(copy); lent?.map_err(to) });
    if let Err(error) = lent { let _ = loader::abort(Endpoint::LOADER, session); return Err(error); }
    loader::commit(Endpoint::LOADER, session)?.map_err(to)
}

fn owner(hold_s: u32) {
    let Some(mut pages) = Pages::new(BYTES) else { fail("OWNER: NO MEMORY FOR THE PAGES", BYTES) };
    fill(pages.as_mut_slice(), 1);
    let shared = pages.share().unwrap_or_else(|error| fail("OWNER: SHARE", error));
    let endpoint = Endpoint::create().unwrap_or_else(|error| fail("OWNER: ENDPOINT", error));
    let borrower = start_borrower(endpoint).unwrap_or_else(|error| fail("OWNER: STARTING THE BORROWER", error));
    let watched = mind::process::watch(borrower, endpoint).is_ok();
    mind::println!("[LEND] OWNER: {} BYTES SHARED; BORROWER PID {} STARTED{}", BYTES, borrower, if watched { ", ITS END WATCHED" } else { "" });
    let (mut leases, mut ends_at) = (0, None);
    loop {
        if ends_at.is_some_and(|at| uptime_ms() >= at) {
            mind::println!("[LEND] OWNER: ENDING WITH LEASE {} LENT", leases);
            return;
        }
        let request = match endpoint.recv_timeout(RECEIVE, 200) {
            Ok(request) => request,
            Err(Error::Other(ERR_TIMEOUT)) => continue,
            Err(error) => fail("OWNER: RECEIVE", error),
        };
        if let Some(exit) = request.exit { mind::println!("[LEND] OWNER: THE BORROWER ENDED (REASON {})", exit.reason); return; }
        if request.cap_received { let _ = ipc::drop_cap(RECEIVE); }
        if !request.is_call { continue; }
        let answer = |reply: Message| if let Err(error) = ipc::reply(&reply) { mind::println!("[LEND] OWNER: REPLY: {:?}", error); };
        match request.data[0] {
            ASK => {
                // A read-only child of the shared pages: what the borrower gets, and what `revoke` takes back.
                let Ok(read_only) = ipc::mint(shared, CAP_READ, 0, 0) else { answer(Message::new(0, 0)); continue };
                leases += 1;
                answer(Message::new(LENT, BYTES).with_cap(read_only, 0));
                mind::println!("[LEND] OWNER: LEASE {} LENT READ-ONLY TO PID {}", leases, request.sender);
            }
            READ => {
                let (seen, intact) = reported(request.data[1]);
                let next = counter(pages.as_slice()) + 1;
                set_counter(pages.as_mut_slice(), next);
                mind::println!("[LEND] OWNER: THE BORROWER READ COUNTER {}, THE PATTERN {}; COUNTER {} WRITTEN", seen, if intact { "INTACT" } else { "WRONG" }, next);
                answer(Message::new(WRITTEN, next as usize));
            }
            SAW => {
                let removed = ipc::revoke(shared);
                mind::println!("[LEND] OWNER: THE BORROWER SAW COUNTER {}; LEASE {} TAKEN BACK: {:?} REMOVED", request.data[1], leases, removed);
                answer(Message::new(TAKEN, removed.unwrap_or(0)));
            }
            HOLDING => {
                ends_at = Some(uptime_ms() + hold_s as usize * 1000);
                mind::println!("[LEND] OWNER: LEASE {} HELD BY THE BORROWER; THE OWNER ENDS IN {} S (OR KILL IT)", leases, hold_s);
                answer(Message::new(HELD, 0));
            }
            ALIVE => answer(Message::new(HERE, 0)),
            other => answer(Message::new(0, other)),
        }
    }
}

fn borrower() {
    let owner = Endpoint(SLOT_INIT);
    let call = |code: usize, word: usize, expected: usize| -> Received {
        match owner.call_timeout(&Message::new(code, word), RECEIVE, 5000) {
            Ok(reply) if reply.data[0] == expected => reply,
            Ok(reply) => fail("BORROWER: UNEXPECTED REPLY", reply.data),
            Err(error) => fail("BORROWER: CALL", error),
        }
    };
    // Round 1: mapped, read, written by the owner while lent, taken back.
    if !call(ASK, 0, LENT).cap_received { fail("BORROWER: NO LEASE CAME", ()) }
    let map = Mapping::new(RECEIVE).unwrap_or_else(|error| fail("BORROWER: MAP", error));
    let (first, intact) = (counter(map.as_slice()), pattern_ok(map.as_slice()));
    mind::println!("[LEND] BORROWER: LEASE 1 MAPPED, {} BYTES READ-ONLY; COUNTER {}, THE PATTERN {}", map.len(), first, if intact { "INTACT" } else { "WRONG" });
    let written = call(READ, report(first, intact), WRITTEN).data[1] as u64;
    let seen = counter(map.as_slice());
    mind::println!("[LEND] BORROWER: THE OWNER WROTE COUNTER {}; READ HERE AS {}{}", written, seen, if seen == written { ": THE SAME PAGES, NOT A COPY" } else { "" });
    call(SAW, seen as usize, TAKEN);
    let kept = mind::dev::cap_info(RECEIVE).0 != 0;
    mind::println!("[LEND] BORROWER: LEASE 1 TAKEN BACK: SLOT {} {}; THE RANGE READS {}", RECEIVE, if kept { "STILL HOLDS IT" } else { "EMPTY" }, reads(map.as_slice()));
    drop(map);
    if kept { let _ = ipc::drop_cap(RECEIVE); }
    // Round 2: lent again, then the owner ends while it is lent.
    if !call(ASK, 0, LENT).cap_received { fail("BORROWER: NO SECOND LEASE CAME", ()) }
    let map = Mapping::new(RECEIVE).unwrap_or_else(|error| fail("BORROWER: MAP AGAIN", error));
    mind::println!("[LEND] BORROWER: LEASE 2 MAPPED; COUNTER {}, THE RANGE READS {}", counter(map.as_slice()), reads(map.as_slice()));
    call(HOLDING, 0, HELD);
    let waiting = uptime_ms();
    loop {
        match owner.call_timeout(&Message::new(ALIVE, 0), 0, 1000) {
            Ok(_) => { mind::time::sleep(100); }
            Err(Error::Other(ERR_TIMEOUT)) => {}
            Err(error) => {
                // The kernel takes the lease back when it clears the ended task away, which may be after this answer (205-KRN-0396).
                let ended = uptime_ms();
                let mut kept = mind::dev::cap_info(RECEIVE).0 != 0;
                while kept && uptime_ms() - ended < REVOKED_WITHIN_MS { mind::time::sleep(1); kept = mind::dev::cap_info(RECEIVE).0 != 0; }
                mind::println!("[LEND] BORROWER: THE OWNER ENDED ({:?}) AFTER {} MS; SLOT {} {}, {} MS LATER; THE RANGE READS {}", error, ended - waiting,
                               RECEIVE, if kept { "STILL HOLDS THE LEASE" } else { "EMPTY" }, uptime_ms() - ended, reads(map.as_slice()));
                break;
            }
        }
        if uptime_ms() - waiting > (MAX_HOLD_S as usize + 60) * 1000 { fail("BORROWER: THE OWNER NEVER ENDED", ()) }
    }
    mind::println!("[LEND] BORROWER: ENDING IN {} S (OR KILL IT)", LINGER_S);
    mind::time::sleep(LINGER_S as usize * 1000);
}
