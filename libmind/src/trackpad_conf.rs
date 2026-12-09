//! A driver's reader of `data/input/trackpad.conf` (700-BLT-0014): through the read-only scope of `data/input/` that
//! init lends in SLOT_INPUT_SETTINGS (700-KRN-0300), at the first poll and every 2 s after, so that a change applies with
//! no restart. What it finds is `hid::SettingsFile`'s to judge and to word; this does the reading and the logging. Once
//! the file is there, a write of it through the scope is tried once and its refusal logged: the driver cannot change
//! what the user set. `usb_hid` and `bt_hci` use it.
use crate::abi::{CAP_KIND_ENDPOINT, SLOT_INPUT_SETTINGS};
use crate::hid::{GestureSettings, Look, SettingsFile, SETTINGS_FILE, SETTINGS_PATH};
use crate::idl::{vfs, wire};
use crate::ipc::Endpoint;

/// How often the file is looked at again.
pub const LOOK_EVERY_MS: u64 = 2000;
// How long a look may wait for vfs_server: a driver's loop waits meanwhile.
const READ_MS: u32 = 250;
// The bytes read: a whole file is 144 at most, with comments some more.
const FILE_MAX: usize = 2048;

/// The file looked at again when due, its lines logged after `tag`.
pub struct Reader { tag: &'static str, file: SettingsFile, due: u64, tried_write: bool }

impl Reader {
    pub const fn new(tag: &'static str) -> Self { Self { tag, file: SettingsFile::new(), due: 0, tried_write: false } }

    /// The settings in force.
    pub fn settings(&self) -> GestureSettings { self.file.settings() }

    /// The file looked at if due: Some(the settings in force) at the first look and when they changed.
    pub fn poll(&mut self, now: u64) -> Option<GestureSettings> {
        if now < self.due { return None; }
        self.due = now + LOOK_EVERY_MS;
        let mut text = [0u8; FILE_MAX];
        let look = match read(&mut text) {
            Read::NoScope => Look::NoScope,
            Read::Missing => Look::Missing,
            Read::Failed => Look::Failed,
            Read::Text(n) => Look::Text { text: &text[..n], cut: n == FILE_MAX },
        };
        let there = matches!(look, Look::Text { .. });
        let tag = self.tag;
        let changed = self.file.seen(look, &mut |said| crate::println!("{} {}", tag, said));
        if there && !self.tried_write { self.tried_write = true; try_write(tag); }
        changed
    }
}

enum Read { NoScope, Missing, Failed, Text(usize) }

fn read(buffer: &mut [u8]) -> Read {
    if crate::dev::cap_info(SLOT_INPUT_SETTINGS).0 != CAP_KIND_ENDPOINT { return Read::NoScope; }
    let scope = Endpoint(SLOT_INPUT_SETTINGS);
    wire::with_timeout(READ_MS, || {
        let Ok(Ok(root)) = vfs::root(scope, "") else { return Read::Failed };
        let read = match vfs::open(scope, root, SETTINGS_FILE, 0) {
            Ok(Ok(file)) => {
                let got = vfs::read(scope, file, 0, buffer.len() as u32, buffer);
                let _ = vfs::close(scope, file);
                match got { Ok(Ok(n)) => Read::Text(n.min(buffer.len())), _ => Read::Failed }
            }
            Ok(Err(vfs::Error::NotFound)) => Read::Missing,
            _ => Read::Failed,
        };
        let _ = vfs::close(scope, root);
        read
    })
}

// The file opened for writing through the scope, neither made nor emptied: vfs_server refuses it (700-KRN-0300's
// criterion 2). Were it let through, the handle is closed unwritten and the log says the scope is not read-only.
fn try_write(tag: &str) {
    let scope = Endpoint(SLOT_INPUT_SETTINGS);
    let result = wire::with_timeout(READ_MS, || {
        let Ok(Ok(root)) = vfs::root(scope, "") else { return None };
        let opened = vfs::open(scope, root, SETTINGS_FILE, crate::fs::MODE_WRITE).ok();
        if let Some(Ok(file)) = opened { let _ = vfs::close(scope, file); }
        let _ = vfs::close(scope, root);
        opened
    });
    match result {
        Some(Err(error)) => crate::println!("{} {} OPENED FOR WRITING THROUGH ITS SCOPE: REFUSED ({:?}), AS IT SHOULD BE", tag, SETTINGS_PATH, error),
        Some(Ok(_)) => crate::println!("{} {} OPENED FOR WRITING THROUGH ITS SCOPE: LET THROUGH, THE SCOPE IS NOT READ-ONLY (CLOSED UNWRITTEN)", tag, SETTINGS_PATH),
        None => crate::println!("{} {} NOT OPENED FOR WRITING: THE FILE SERVICE DID NOT ANSWER", tag, SETTINGS_PATH),
    }
}
