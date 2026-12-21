// 000-LNK-0063: a vector grown to 4 MiB (mmap, then mremap moving it), summed, then an 8 MiB block written; no threads.
fn main() {
    let mut v: Vec<u64> = Vec::new();
    for i in 0..500_000u64 { v.push(i); }
    let s = v.iter().sum::<u64>();
    println!("sum {}", s);
    drop(v);
    let big = vec![7u8; 8 << 20];
    let mut t = 0u64;
    let mut i = 0;
    while i < big.len() { t += big[i] as u64; i += 4096; }
    println!("big {} touched {}", big.len(), t);
}
