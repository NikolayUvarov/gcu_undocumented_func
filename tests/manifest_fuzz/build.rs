// What the bootloader's own build.rs writes, for the reader under test: a root set and the test boot key, here the public
// half of the fixed seed [0x35; 32] the fuzzer signs with.
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let key = "a6d2455ea3a5771aba9fcb037924114c92f9f325049f6b4269e739d9048bb869";
    let bytes: Vec<String> = (0..32).map(|i| format!("0x{}", &key[2 * i..2 * i + 2])).collect();
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("boot_key.rs");
    fs::write(out, format!("pub const ROOT_KEYS: [[u8; 32]; 1] = [[0; 32]];\npub const ROOT_THRESHOLD: u8 = 1;\npub const ROOT_TEST_KEYS: bool = false;\npub const TEST_BOOT_KEY: [u8; 32] = [{}];\n", bytes.join(", "))).unwrap();
}
