#![no_std]
//! Standalone `mind_std` Rust verification binary (`rstd.elf`) built via `ports/toolchain/mind-cargo elf` and linked
//! against `libmind_posix.a` (650-DEV-0004).

use mind_std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use mind_std::env;
use mind_std::fs::{self, File};
use mind_std::io::{self, BufReader, BufWriter, ErrorKind, Read, Seek, SeekFrom, Write};
use mind_std::net::TcpStream;
use mind_std::prelude::*;
use mind_std::process::Command;
use mind_std::sync::{Arc, Condvar, Mutex, OnceLock, RwLock};
use mind_std::thread;
use mind_std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mind_std::request!(
    mind_std::REQUEST_CONSOLE | mind_std::REQUEST_FILES | mind_std::REQUEST_NETWORK,
    memory: 64
);
mind_std::about!("rstd — standalone Rust mind_std POSIX verification program (650-DEV-0004)");
mind_std::main!(run);

static GLOBAL_CFG: OnceLock<String> = OnceLock::new();

fn check_env_collections_sync_time() -> Result<(), String> {
    env::set_var("MIND_RUST_STD_KEY", "active");
    if env::var("MIND_RUST_STD_KEY").as_deref() != Ok("active") {
        return Err(String::from("env::set_var/var mismatch"));
    }
    env::remove_var("MIND_RUST_STD_KEY");
    if env::var("MIND_RUST_STD_KEY").is_ok() {
        return Err(String::from("env::remove_var failed"));
    }

    let mut map = HashMap::new();
    let mut set = HashSet::new();
    for i in 0..40u32 {
        let key = mind_std::format!("key_{}", i);
        map.insert(key.clone(), i * 3);
        set.insert(key);
    }
    if map.len() != 40 || set.len() != 40 || map.get("key_17") != Some(&51) || map.remove("key_5") != Some(15) {
        return Err(String::from("HashMap/HashSet check failed"));
    }

    let mut btree = BTreeMap::new();
    btree.insert("b", 2);
    btree.insert("a", 1);
    let mut dq = VecDeque::new();
    dq.push_back(10);
    dq.push_front(5);
    if btree.len() != 2 || dq.pop_front() != Some(5) {
        return Err(String::from("BTreeMap/VecDeque check failed"));
    }

    let shared = Arc::new(Mutex::new(10u64));
    *shared.lock().map_err(|_| String::from("mutex lock"))? += 32;
    let rw = RwLock::new(String::from("init"));
    rw.write().map_err(|_| String::from("rwlock write"))?.push_str("_ok");
    if *shared.lock().unwrap() != 42 || rw.read().unwrap().as_str() != "init_ok" {
        return Err(String::from("Mutex/RwLock check failed"));
    }
    if GLOBAL_CFG.get_or_init(|| String::from("ready")) != "ready" {
        return Err(String::from("OnceLock check failed"));
    }

    let t0 = Instant::now();
    thread::sleep(Duration::from_millis(10));
    if t0.elapsed().is_zero() {
        return Err(String::from("Instant/sleep did not advance"));
    }
    let sys_dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| String::from("SystemTime before UNIX_EPOCH"))?;
    if sys_dur.as_secs() < 946_684_800 {
        return Err(String::from("SystemTime epoch invalid"));
    }
    if thread::available_parallelism().map(|n| n.get()).unwrap_or(0) < 1 {
        return Err(String::from("available_parallelism failed"));
    }

    // Preemptive ABI-54 `mind_std::thread::spawn` + `Mutex` + `Condvar`, while ambient `Command::spawn` remains Unsupported (MC-12.3).
    let pair = Arc::new((Mutex::new(0u32), Condvar::new()));
    let mut handles = Vec::new();
    for i in 1..=4u32 {
        let p = Arc::clone(&pair);
        handles.push(thread::try_spawn(move || {
            let mut g = p.0.lock().unwrap();
            *g += i * 10;
            p.1.notify_all();
            i
        }).map_err(|e| mind_std::format!("try_spawn failed: {}", e))?);
    }
    let mut joined_sum = 0u32;
    for h in handles {
        joined_sum += h.join().map_err(|e| mind_std::format!("join failed: {}", e))?;
    }
    if joined_sum != 10 || *pair.0.lock().unwrap() != 100 {
        return Err(String::from("mind_std multithread sum mismatch"));
    }
    match Command::new("helper").arg("--check").spawn() {
        Err(e) if e.kind() == ErrorKind::Unsupported => {}
        other => return Err(mind_std::format!("expected Unsupported from Command::spawn, got {:?}", other.err())),
    }
    Ok(())
}

fn check_fs_io() -> io::Result<()> {
    let _ = fs::remove_file("/ram/rstd_dir/sub/moved.txt");
    let _ = fs::remove_file("/ram/rstd_dir/sub/data.txt");
    let _ = fs::remove_dir("/ram/rstd_dir/sub");
    let _ = fs::remove_dir("/ram/rstd_dir");

    fs::create_dir_all("/ram/rstd_dir/sub")?;
    let prev_cwd = env::current_dir()?;
    env::set_current_dir("/ram/rstd_dir/sub")?;

    {
        let f = File::create("data.txt")?;
        let mut bw = BufWriter::new(f);
        writeln!(bw, "line_one=100")?;
        writeln!(bw, "line_two=200")?;
        bw.flush()?;
    }

    fs::rename("data.txt", "moved.txt")?;
    let meta = fs::metadata("moved.txt")?;
    if !meta.is_file() || meta.len() != 26 {
        return Err(io::Error::new(ErrorKind::InvalidData, "unexpected moved.txt size"));
    }

    {
        let mut f = File::open("moved.txt")?;
        f.seek(SeekFrom::Start(13))?;
        let mut br = BufReader::new(f);
        let mut line = String::new();
        br.read_line(&mut line)?;
        if line != "line_two=200\n" {
            return Err(io::Error::new(ErrorKind::InvalidData, "BufReader line mismatch"));
        }
    }

    let mut saw_moved = false;
    for entry in fs::read_dir(".")? {
        let entry = entry?;
        if entry.file_name() == "moved.txt" {
            saw_moved = true;
        }
    }
    if !saw_moved {
        return Err(io::Error::new(ErrorKind::NotFound, "read_dir missed moved.txt"));
    }

    env::set_current_dir(&prev_cwd)?;
    fs::remove_file("/ram/rstd_dir/sub/moved.txt")?;
    fs::remove_dir("/ram/rstd_dir/sub")?;
    fs::remove_dir("/ram/rstd_dir")?;
    Ok(())
}

fn check_tcp(host: &str, port: u16) -> io::Result<()> {
    let mut stream = TcpStream::connect((host, port))?;
    stream.set_nodelay(true)?;
    stream.write_all(b"PING rust_std\n")?;
    let mut buf = [0u8; 64];
    let n = stream.read(&mut buf)?;
    if n >= 14 && &buf[..14] == b"PONG rust_std\n" {
        println!("RUST_STD_TCP PASS");
        Ok(())
    } else {
        Err(io::Error::new(ErrorKind::InvalidData, "unexpected TCP echo"))
    }
}

fn run() -> Result<(), String> {
    check_env_collections_sync_time()?;
    check_fs_io().map_err(|e| mind_std::format!("fs/io failed: {}", e))?;

    let argv: Vec<String> = env::args().collect();
    let mut i = 1usize;
    while i + 2 < argv.len() {
        if argv[i] == "--tcp" {
            let port: u16 = argv[i + 2].parse().map_err(|_| String::from("bad tcp port"))?;
            check_tcp(&argv[i + 1], port).map_err(|e| mind_std::format!("tcp failed: {}", e))?;
            i += 2;
        }
        i += 1;
    }

    println!("RUST_STD_SMOKE PASS");
    Ok(())
}
