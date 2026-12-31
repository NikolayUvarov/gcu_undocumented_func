//! What each block driver answers `block.wit`'s `model` from (352-DRV-0118): an ATA drive's IDENTIFY words (`ata`, `ahci`),
//! an NVMe controller's MN, a USB disk's standard INQUIRY; each as `mind::block::serve` then shows it (`shown_model`).
#![allow(dead_code)] // the modules' other parts are driven by their own tests
#[path = "../common/abi.rs"]
mod abi;
#[path = "../libmind/src/arch/mod.rs"]
mod arch;
#[path = "../libmind/src/sys.rs"]
mod sys;
mod idl { pub mod block { #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)] pub enum Flushing { #[default] Cache = 0, None = 1, Refused = 2 } } }
#[path = "../libmind/src/block_protocol.rs"]
mod block_protocol;
#[path = "../ahci/src/model.rs"]
mod ata;
#[path = "../nvme/src/guard.rs"]
mod guard;
#[path = "../usb_storage/src/inquiry.rs"]
mod inquiry;

fn shown(raw: &[u8]) -> String {
    let (text, len) = block_protocol::shown_model(raw);
    String::from_utf8(text[..len].to_vec()).unwrap()
}

// An IDENTIFY answer's 512 bytes as they come over the wire, `model` in words 27 to 46: each word's low byte first, so the
// first character of a pair second. The words around the field hold letters, which must not reach the model.
fn identify(model: &str) -> [u8; 512] {
    let mut bytes = [b'#'; 512];
    for (i, b) in format!("{model:<40}").bytes().enumerate() { bytes[54 + (i ^ 1)] = b; }
    bytes
}

#[test]
fn an_ata_drives_words_are_swapped() {
    for name in ["QEMU HARDDISK", "APPLE SSD SM256E", "ODD", "A MODEL THAT FILLS ALL FORTY CHARACTERS!"] {
        let bytes = identify(name);
        // As ahci takes a word from its buffer, and as ata reads it from the data port.
        assert_eq!(shown(&ata::model(|i| u16::from_le_bytes([bytes[i * 2], bytes[i * 2 + 1]]))), name);
    }
    // QEMU's own words for "QEMU HARDDISK": 'Q' and 'E' in one word, the first in the high byte.
    assert_eq!(&ata::model(|i| if i == 27 { 0x5145 } else { 0x2020 })[..3], b"QE ");
    assert_eq!(shown(&ata::model(|_| 0)), "", "a drive that names nothing");
    assert_eq!(shown(&ata::model(|_| 0xFFFF)), "?".repeat(40), "a floating bus puts nothing unprintable in a list");
}

#[test]
fn an_nvme_controllers_model_loses_its_padding() {
    for pad in [b' ', 0] {
        let mut controller = [pad; 72];
        controller[..4].copy_from_slice(&[0x36, 0x1B, 0xF4, 0x1A]);
        controller[4..24].copy_from_slice(b"THE SERIAL NUMBER   "); // SN, before the model: never shown
        controller[24..38].copy_from_slice(b"QEMU NVMe Ctrl");
        controller[64..72].copy_from_slice(b"8.2.2   ");
        assert_eq!(shown(&guard::model(&controller)), "QEMU NVMe Ctrl", "padded with {pad:02X}");
    }
}

fn standard(vendor: &[u8; 8], product: &[u8; 16]) -> Vec<u8> {
    let mut data = vec![0u8, 0x80, 5, 2, 31, 0, 0, 0]; // a removable disk, 31 bytes more
    data.extend(vendor); data.extend(product); data.extend(b"2.5+");
    data
}
fn disk(answer: Option<&[u8]>) -> String { let (text, len) = inquiry::model(answer); shown(&text[..len]) }

#[test]
fn a_usb_disks_vendor_and_product_are_joined_by_one_space() {
    assert_eq!(inquiry::COMMAND, [0x12, 0, 0, 0, 36, 0]);
    assert_eq!(disk(Some(&standard(b"JetFlash", b"Transcend 16GB  "))), "JetFlash Transcend 16GB");
    assert_eq!(disk(Some(&standard(b"QEMU    ", b"QEMU HARDDISK   "))), "QEMU QEMU HARDDISK");
    assert_eq!(disk(Some(&standard(b"Generic\0", b"STORAGE DEVICE\0\0"))), "Generic STORAGE DEVICE");
    // One of the two alone, without a space of its own; both at their full length; the revision never.
    assert_eq!(disk(Some(&standard(b"        ", b"USB Flash Disk  "))), "USB Flash Disk");
    assert_eq!(disk(Some(&standard(b"SanDisk ", &[0; 16]))), "SanDisk");
    assert_eq!(disk(Some(&standard(b"ABCDEFGH", b"IJKLMNOPQRSTUVWX"))), "ABCDEFGH IJKLMNOPQRSTUVWX");
    assert_eq!(disk(Some(&standard(b"A\x07C     ", b"\xFFOLD            "))), "A?C ?OLD", "nothing unprintable in a list");
}

#[test]
fn a_refused_or_cut_inquiry_leaves_no_model() {
    assert_eq!(disk(None), "");
    let whole = standard(b"JetFlash", b"Transcend 16GB  ");
    for cut in [0, 5, 8, 16, 31] { assert_eq!(disk(Some(&whole[..cut])), "", "{cut} bytes"); }
    assert_eq!(disk(Some(&whole[..32])), "JetFlash Transcend 16GB", "the product is whole");
}
