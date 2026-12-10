// The sessions the SSH service holds (265-NET-0111, MC-5.1): a client's at most PER_CLIENT, all at most IN_ALL.
// No libmind: tests/ssh_admit_host.rs runs it on the host.

/// Sessions one client holds at most.
pub const PER_CLIENT: usize = 4;
/// Sessions the service holds at most.
pub const IN_ALL: usize = 8;

/// Why a new session is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused { Client, All }

/// Whether `pid` may attach one more session, `owners` being the owner of each session held.
pub fn admit(owners: impl Iterator<Item = u64>, pid: u64) -> Result<(), Refused> {
    let (mut all, mut theirs) = (0, 0);
    for owner in owners { all += 1; if owner == pid { theirs += 1; } }
    if theirs >= PER_CLIENT { return Err(Refused::Client); }
    if all >= IN_ALL { return Err(Refused::All); }
    Ok(())
}
