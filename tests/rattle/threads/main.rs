// 000-LNK-0064: four threads on the program's heap, each growing a vector of its own (mmap, mremap) and summing it.
use std::thread;

fn work(t: u64) -> u64 {
    let mut v: Vec<u64> = Vec::new();
    let mut i = 0u64;
    while i < 100_000 { v.push(i * (t + 1)); i += 1; }
    let mut s = 0u64;
    for x in v.iter() { s += *x; }
    s
}

fn main() {
    let a = thread::spawn(|| work(0));
    let b = thread::spawn(|| work(1));
    let c = thread::spawn(|| work(2));
    let d = thread::spawn(|| work(3));
    let (sa, sb, sc, sd) = (a.join().unwrap(), b.join().unwrap(), c.join().unwrap(), d.join().unwrap());
    println!("sums {} {} {} {}", sa, sb, sc, sd);
    println!("total {}", sa + sb + sc + sd);
}
