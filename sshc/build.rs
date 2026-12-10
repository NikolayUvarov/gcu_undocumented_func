// The linker script asks for a 256 KiB stack in its PT_GNU_STACK header (265-APP-0169): a change to it relinks sshc.
fn main() {
    println!("cargo:rerun-if-changed=linker.ld");
}
