//! Standard Rust (`edition = "2024"`, real `std` via `cargo -Z build-std=core,alloc,std,panic_abort`)
//! guest smoke binary (`bstdsmk.elf`, `650-DEV-0017`).

use std::collections::HashMap;
use std::env;
use std::fs;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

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

    // 3. Filesystem (`std::fs::write` / `read_to_string` / `metadata` / `remove_file`)
    let tmp_path = env::temp_dir().join("mind_build_std_check.txt");
    let payload = "rust-2024-std-on-mind-core\n";
    fs::write(&tmp_path, payload).expect("std::fs::write failed");
    let meta = fs::metadata(&tmp_path).expect("std::fs::metadata failed");
    assert!(meta.is_file());
    assert_eq!(meta.len(), payload.len() as u64);
    let roundtrip = fs::read_to_string(&tmp_path).expect("std::fs::read_to_string failed");
    assert_eq!(roundtrip, payload);
    fs::remove_file(&tmp_path).expect("std::fs::remove_file failed");

    // 4. Monotonic & wall-clock time
    let _elapsed = t0.elapsed();
    let _wall = SystemTime::now().duration_since(UNIX_EPOCH);

    println!("BUILD_STD_SMOKE PASS");
}
