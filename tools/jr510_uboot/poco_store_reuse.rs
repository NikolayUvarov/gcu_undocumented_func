#[test]
fn poco_pair_at_end_of_store() {
    const SECTORS: usize = 262144;
    const OWNER_ID: u16 = rights::OWNER_UPDATER | OWNER;
    // Mark each chunk so that the two releases do not collapse into a few shared records.
    fn fill(seed: u32, n: usize) -> Vec<u8> {
        let mut bytes = vec![0x56; n];
        for (i, chunk) in bytes.chunks_mut(dag::CHUNK).enumerate() {
            chunk[..4].copy_from_slice(&seed.to_le_bytes());
            chunk[4..8].copy_from_slice(&(i as u32).to_le_bytes());
        }
        bytes
    }
    let mut medium = Memory::new(SECTORS);
    let mut keep = Vec::new();
    for (step, len) in [42087664, 42107648, 42106032, 42112744, 42108612]
        .into_iter()
        .enumerate()
    {
        let mut room = Room::new(16384);
        let mut s = mount(&mut medium, &mut room).unwrap();
        let st = s.stats();
        println!(
            "mount {step} indexed {} end {} free {} corrupt {} damaged {}",
            st.blocks, st.used, st.free, st.corrupt, st.damaged
        );
        assert_eq!((st.corrupt, st.damaged), (0, 0));
        for &(id, root, seed, size) in &keep {
            assert!(s.pins(OWNER_ID).any(|p| p.id == id && p.root() == root));
            assert!(read_object(&mut s, &root) == fill(seed, size));
        }
        if keep.len() == 2 {
            let old = keep.remove(0);
            s.unpin(old.0, OWNER_ID).unwrap();
        }
        let before = s.stats().blocks;
        s.set_time(LEASE_NS + 1);
        let mut builder = Box::new(dag::Builder::new());
        let data = fill(step as u32, len);
        builder.write(&mut s, &data).unwrap();
        let root = builder.finish(&mut s).unwrap().0;
        if step == 2 {
            assert!(s.stats().blocks < before);
        }
        let id = s.pin(&root, OWNER_ID).unwrap();
        keep.push((id, root, step as u32, len));
        // A128 reported a high water mark of 262139 sectors just before collection.
        if step == 1 {
            let mut i = 0u64;
            while s.stats().free > 5 {
                let gap = s.stats().free - 5;
                let n = if gap >= record_sectors(BLOCK_MAX) as u64 {
                    BLOCK_MAX
                } else {
                    (gap as usize - 1) * SECTOR + 8
                };
                let mut pad = vec![0x67; n];
                pad[..8].copy_from_slice(&i.to_le_bytes());
                s.put(Codec::Raw, &pad).unwrap();
                i += 1;
            }
            assert_eq!(s.stats().used, 262139);
        }
    }
    let mut room = Room::new(16384);
    let mut s = mount(&mut medium, &mut room).unwrap();
    assert_eq!((s.stats().corrupt, s.stats().damaged), (0, 0));
    assert_eq!(s.pins(OWNER_ID).count(), 2);
    for (id, root, seed, n) in keep {
        assert!(s.pins(OWNER_ID).any(|p| p.id == id && p.root() == root));
        assert!(read_object(&mut s, &root) == fill(seed, n));
    }
}
