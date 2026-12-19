//! Standard Rust (`edition = "2024"`, real `std` via `cargo -Z build-std=core,alloc,std,panic_abort`)
//! guest smoke binary (`bstdsmk.elf`, `650-DEV-0017` & `650-DEV-0018`): exercises `std::thread::spawn`,
//! native ELF `PT_TLS` `std::thread_local!` with `Drop` destructors, futex `Mutex`/`Condvar`/`Barrier`,
//! `std::io::pipe()`, `std::os::fd`, and `std::os::unix::{fs::FileExt, net::UnixStream::pair}`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Condvar, Mutex};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

static TLS_DROPS: AtomicUsize = AtomicUsize::new(0);

struct TlsGuard(u32);
impl Drop for TlsGuard {
    fn drop(&mut self) {
        if self.0 != 0 {
            TLS_DROPS.fetch_add(1, Ordering::SeqCst);
        }
    }
}

thread_local! {
    static WORKER_TLS: RefCell<TlsGuard> = const { RefCell::new(TlsGuard(0)) };
}

fn main() {
    let t0 = Instant::now();

    // 1. CSPRNG (`getrandom` 0.4 + `std` HashMap random seed)
    let mut rnd = [0u8; 32];
    getrandom::fill(&mut rnd).expect("getrandom::fill must succeed");
    assert!(rnd.iter().any(|&b| b != 0), "CSPRNG returned all zeroes");

    let mut map = HashMap::new();
    map.insert("engine".to_string(), "MIND-build-std".to_string());
    map.insert("edition".to_string(), "2024".to_string());
    assert_eq!(map.get("engine").map(String::as_str), Some("MIND-build-std"));

    // 2. Command-line arguments (`std::env::args`)
    let argv: Vec<String> = env::args().collect();
    assert!(!argv.is_empty(), "std::env::args must have argv[0]");

    // 3. Filesystem + `std::os::fd` (`OwnedFd` round-trip) + `std::os::unix::fs::FileExt` (`read_at`/`write_at`)
    let tmp_path = env::temp_dir().join("mind_build_std_check.txt");
    let payload = "rust-2024-std-on-mind-core\n";
    fs::write(&tmp_path, payload).expect("std::fs::write failed");
    {
        let f = OpenOptions::new().read(true).write(true).open(&tmp_path).expect("open rw");
        assert!(f.as_raw_fd() >= 3);
        let raw = f.into_raw_fd();
        let owned = unsafe { OwnedFd::from_raw_fd(raw) };
        let f2 = fs::File::from(owned);
        f2.write_all_at(b"MIND", 0).expect("FileExt::write_all_at");
        let mut head = [0u8; 9];
        f2.read_exact_at(&mut head, 0).expect("FileExt::read_exact_at");
        assert_eq!(&head, b"MIND-2024");
    }
    fs::remove_file(&tmp_path).expect("std::fs::remove_file failed");

    // 4. `std::io::pipe()` and `std::os::unix::net::UnixStream::pair()` across threads
    let (mut pr, mut pw) = io::pipe().expect("std::io::pipe");
    let (mut u0, mut u1) = UnixStream::pair().expect("UnixStream::pair");
    let pipe_thread = thread::spawn(move || {
        pw.write_all(b"std-pipe-ok").expect("pipe write");
        drop(pw);
        u0.write_all(b"unix-pair-ok").expect("unix write");
        let mut ack = [0u8; 3];
        u0.read_exact(&mut ack).expect("unix read ack");
        assert_eq!(&ack, b"ACK");
    });
    let mut pbuf = String::new();
    pr.read_to_string(&mut pbuf).expect("pipe read_to_string");
    assert_eq!(pbuf, "std-pipe-ok");
    let mut ubuf = [0u8; 12];
    u1.read_exact(&mut ubuf).expect("unix read_exact");
    assert_eq!(&ubuf, b"unix-pair-ok");
    u1.write_all(b"ACK").expect("unix write ack");
    pipe_thread.join().expect("join pipe_thread");

    // 5. 4 preemptive `std::thread::spawn` workers with `Barrier` + `Mutex`/`Condvar` + `thread_local!` `Drop`
    let barrier = Arc::new(Barrier::new(4));
    let state = Arc::new((Mutex::new(0u32), Condvar::new()));
    let mut workers = Vec::new();
    for id in 1..=4u32 {
        let b = Arc::clone(&barrier);
        let st = Arc::clone(&state);
        workers.push(thread::spawn(move || {
            WORKER_TLS.with(|cell| {
                cell.borrow_mut().0 = id * 100;
            });
            b.wait();
            let val = WORKER_TLS.with(|cell| cell.borrow().0);
            let mut g = st.0.lock().unwrap();
            *g += val;
            st.1.notify_all();
            val
        }));
    }
    let mut total = 0u32;
    for w in workers {
        total += w.join().expect("worker join");
    }
    assert_eq!(total, 1000);
    assert_eq!(*state.0.lock().unwrap(), 1000);
    assert_eq!(TLS_DROPS.load(Ordering::SeqCst), 4, "all 4 worker thread_local! destructors must run");

    let _elapsed = t0.elapsed();
    let _wall = SystemTime::now().duration_since(UNIX_EPOCH);

    println!("BUILD_STD_SMOKE PASS");
}
