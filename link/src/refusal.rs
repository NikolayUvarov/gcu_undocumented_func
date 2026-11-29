// What link answers when data/link/ fails a request (100004-LNK-0053): a missing name, and a missing data/link/, is
// NOT_FOUND; a change to a volume that cannot be written is READ_ONLY (the protocol's additions of 2026-11-29), and
// link's log says why; a name or a grant that does not allow it stays DENIED. Host-tested in tests/link_refusal_host.rs.

/// The protocol's codes and the requests that change data/link/ (linkproto::endpoint; main.rs checks they agree).
pub const NOT_FOUND: u8 = 1;
pub const DENIED: u8 = 2;
pub const IO: u8 = 3;
pub const NOT_EMPTY: u8 = 8;
pub const EXISTS: u8 = 9;
pub const READ_ONLY: u8 = 10;
pub const PUT_OPEN: u8 = 10;
pub const PUT_DATA: u8 = 11;
pub const PUT_CLOSE: u8 = 12;
pub const DELETE: u8 = 18;
pub const MKDIR: u8 = 19;
pub const MOVE: u8 = 21;
pub const RMDIR: u8 = 22;

/// How a request on data/link/ failed, from the volume's answer: `NoPlace` is no client for data/link/ from init,
/// which happens when the volume could not make the directory (a read-only card, 100004-MOB-0004, or no disk: link
/// cannot tell which, and init's and vfs_server's lines say).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault { NotFound, Exists, NotEmpty, ReadOnly, Denied, NoPlace, Failed }

/// Whether request `kind` changes data/link/; the others read it.
pub fn changes(kind: u8) -> bool { matches!(kind, PUT_OPEN | PUT_DATA | PUT_CLOSE | DELETE | MKDIR | MOVE | RMDIR) }

/// The code request `kind` is refused with.
pub fn code(fault: Fault, kind: u8) -> u8 {
    match fault {
        Fault::NotFound => NOT_FOUND,
        Fault::NoPlace if !changes(kind) => NOT_FOUND,
        Fault::Exists => EXISTS,
        Fault::NotEmpty => NOT_EMPTY,
        Fault::ReadOnly | Fault::NoPlace => READ_ONLY,
        Fault::Denied => DENIED,
        Fault::Failed => IO,
    }
}

/// What link's log says of the refusal, when the volume is why a change is refused.
pub fn why(fault: Fault, kind: u8) -> Option<&'static str> {
    match fault {
        Fault::ReadOnly => Some("THE VOLUME IS READ-ONLY"),
        Fault::NoPlace if changes(kind) => Some("NO data/link/ FROM INIT, WHICH THE VOLUME COULD NOT MAKE: A READ-ONLY VOLUME, OR NO DISK"),
        _ => None,
    }
}
