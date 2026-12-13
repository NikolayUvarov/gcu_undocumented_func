//! `effector status`'s lines (750-APP-0187, for 205-EFF-0042 and 205-KRN-0353): where the Effector gateway keeps its
//! private state and whether it is gone at the next boot (`effector.wit` 2.1 `state`), and its policy and work from
//! `status`. No system calls: tests/shell_host.rs.
use alloc::format;
use alloc::string::String;

/// What the gateway answered, or why it did not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gateway<'a> { Runs { volatile: bool, directory: &'a str }, NotRunning, NoClient, NoAnswer, Failed }

/// The lines `effector status` prints: the gateway's state, and the agent's directory by the same rule.
pub fn lines(gateway: Gateway, work: Option<(bool, bool)>) -> alloc::vec::Vec<String> {
    let mut out = alloc::vec::Vec::new();
    match gateway {
        Gateway::Runs { volatile, directory } => {
            if let Some((policy, busy)) = work {
                out.push(format!("EFFECTOR: THE GATEWAY RUNS; {}; {}", if policy { "ITS POLICY IS LOADED" } else { "NO POLICY IS LOADED, SO IT DENIES EVERYTHING" },
                                 if busy { "AN ACTION RUNS" } else { "NO ACTION RUNS" }));
            } else {
                out.push(String::from("EFFECTOR: THE GATEWAY RUNS"));
            }
            out.push(state(volatile, directory));
            if let Some(agent) = directory.strip_suffix("effector_gw") { out.push(format!("THE AGENT'S STATE: {}effector, BY THE SAME RULE", agent)); }
        }
        Gateway::NotRunning => out.push(String::from("EFFECTOR: THE GATEWAY DOES NOT RUN (NO MODE IS ON: MODE SHOWS THEM)")),
        Gateway::NoClient => out.push(String::from("EFFECTOR: THE SHELL HOLDS NO CLIENT OF THE GATEWAY")),
        Gateway::NoAnswer => out.push(String::from("EFFECTOR: THE GATEWAY DID NOT ANSWER IN 2 S")),
        Gateway::Failed => out.push(String::from("EFFECTOR: THE GATEWAY'S ANSWER COULD NOT BE READ")),
    }
    out
}

/// Where the state is kept, as EFF's request words it.
pub fn state(volatile: bool, directory: &str) -> String {
    if volatile { format!("STATE: VOLATILE IN {} (GONE AT THE NEXT BOOT)", directory) } else { format!("STATE: KEPT IN {}", directory) }
}
