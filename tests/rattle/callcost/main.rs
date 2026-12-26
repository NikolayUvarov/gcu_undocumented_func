// 000-LNK-0063: the cost of one translated system call: clock_gettime (no vDSO under MIND) called 100 000 times.
use std::time::Instant;

fn main() {
    let n: u64 = 100_000;
    let start = Instant::now();
    let mut last = start;
    let mut i = 0;
    while i < n { last = Instant::now(); i += 1; }
    let ns = last.duration_since(start).as_nanos() as u64;
    println!("calls {} ns {} per call {}", n, ns, ns / n);
}
