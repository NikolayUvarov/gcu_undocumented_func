// An ATA drive's model from its IDENTIFY words, as the drive gives it (352-DRV-0118): words 27 to 46, each word's first
// character in its high byte (ACS-3, 7.12.7.13), padded with spaces. `ata` and `ahci` share it; tests/drive_model_host.rs.

pub fn model(word: impl Fn(usize) -> u16) -> [u8; 40] {
    core::array::from_fn(|i| word(27 + i / 2).to_be_bytes()[i % 2])
}
