// Who a grant is tied to when the network stack was started anew and is told it again (500-NET-0145).

/// `Open`: tied to nothing, as before. `Task`: to this task. `Helper`: to the first task of the package helper of the
/// grant's name. `Over`: the task it was tied to has ended, and so has the grant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tie { Open, Task(u64), Helper, Over }

/// The tie of `program`'s grant: `pid` is the task its launcher named, `task` the one the stack last said it is tied to. A
/// helper's (`<package>/<name>`) is that task's alone once one has used it, or another task of the name would take it.
pub fn tie(program: &str, pid: u64, task: u64, alive: impl Fn(u64) -> bool) -> Tie {
    let owner = if program.contains('/') { task } else { pid };
    match owner { 0 if program.contains('/') => Tie::Helper, 0 => Tie::Open, owner if alive(owner) => Tie::Task(owner), _ => Tie::Over }
}
