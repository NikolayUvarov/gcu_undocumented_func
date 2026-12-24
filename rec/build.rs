// The linker script asks for a 256 KiB stack in its PT_GNU_STACK header (269-APP-0273): a change to it relinks rec.
fn main() {
    println!("cargo:rerun-if-changed=linker.ld");
}
