#!/usr/bin/env bash
# Build the separate POCO C40 lab probe with x18 reserved for U-Boot, including in core.
cd "$REPO"
o="$WORK"
set -eu
rt="$o/stats-rust"
mkdir -p "$rt"
cat >"$rt/Cargo.toml" <<TOML
[package]
name = "jrbench"
edition = "2021"
version = "0.0.1"

[lib]
path = "$PWD/tools/jr510_uboot/wcn_rust.rs"
crate-type = ["staticlib"]

[profile.release]
opt-level = "s"
lto = "fat"
codegen-units = 1
panic = "abort"
TOML
export JR510_SERVICE_LOOP="$rt/driver.rs"
python3 -B "$HERE/bench-loop.py" "$JR510_SERVICE_LOOP"
RUSTFLAGS="-Zfixed-x18=yes -Crelocation-model=pic" cargo build --offline --target-dir "$rt/target" --manifest-path "$rt/Cargo.toml" --release --target aarch64-unknown-none-softfloat -Zbuild-std=core
ar="$rt/target/aarch64-unknown-none-softfloat/release/libjrbench.a"
member=$(aarch64-linux-gnu-ar t "$ar"|grep '^jrbench-.*\.rcgu\.o$')
test "$(echo "$member" |wc -l)" = 1
aarch64-linux-gnu-ar p "$ar" "$member" >"$o/rust.o"
aarch64-linux-gnu-objdump -d "$o/rust.o" >"$o/rust.s"
if grep -E '\b[wx]18\b' "$o/rust.s";then exit 1;fi
aarch64-linux-gnu-nm --undefined-only "$o/rust.o"
aarch64-linux-gnu-size "$o/rust.o"
cp "$o/rust.o" "$SRC/board/jlq/jr510/rust_w7.prebuilt"
