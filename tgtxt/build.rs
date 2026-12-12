// Relink tgtxt when linker.ld (256 KiB PT_GNU_STACK) changes.
fn main() {
    println!("cargo:rerun-if-changed=linker.ld");
}
