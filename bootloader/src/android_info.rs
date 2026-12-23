// Android Image handoff (100005-PRT-0024). No allocation and no access through a firmware-supplied address.
use crate::{abi::{BootInfo, ProgramImage, StatPhys}, fdt::{Node, Tree}, handoff};
use core::ops::Range;

const PAGE: u64 = 4096;
const LOADER_DATA: u32 = 2;
const CONVENTIONAL: u32 = 7;
const BAD_TREE: &str = "Malformed FDT";
type Check<T = ()> = Result<T, &'static str>;

fn property<'a>(node: &Node<'a>, name: &str) -> Check<Option<&'a [u8]>> {
    let mut found = node.props().filter(|(n, _)| *n == name.as_bytes());
    let value = found.next().map(|(_, v)| v);
    if found.next().is_some() { return Err(BAD_TREE); }
    Ok(value)
}

fn cells(node: &Node) -> Check<(u32, u32)> {
    let count = |name| -> Check<u32> {
        Ok(u32::from_be_bytes(property(node, name)?.ok_or(BAD_TREE)?.try_into().map_err(|_| BAD_TREE)?))
    };
    Ok((count("#address-cells")?, count("#size-cells")?))
}

fn exclude(image: &Range<u64>, start: u64, size: u64, overlap: &'static str) -> Check {
    let end = start.checked_add(size).ok_or("FDT reservation overflow")?;
    if size != 0 && start < image.end && end > image.start { return Err(overlap); }
    Ok(())
}

fn reservation(node: &Node, address: u32, size: u32, image: &Range<u64>) -> Check {
    let Some(raw) = property(node, "reg")? else {
        // A dynamic reservation has no address yet. Its size grants no memory to the loader.
        let bytes = property(node, "size")?.ok_or(BAD_TREE)?;
        if bytes.len() != 4 * size as usize || bytes.iter().all(|&b| b == 0) { return Err(BAD_TREE); }
        return Ok(());
    };
    let stride = 4 * (address + size) as usize;
    let mut consumed = 0;
    for (base, bytes) in node.reg().ok_or(BAD_TREE)? {
        exclude(image, base, bytes, "FDT /reserved-memory overlaps Image")?;
        consumed += stride;
    }
    if consumed == 0 || consumed != raw.len() { return Err(BAD_TREE); }
    Ok(())
}

// ABL may describe the ramdisk in /chosen without adding a reservation.
fn initrd(node: &Node, image: &Range<u64>) -> Check {
    let start = property(node, "linux,initrd-start")?;
    let end = property(node, "linux,initrd-end")?;
    let addr = |raw: &[u8]| -> Check<u64> {
        match raw.len() {
            4 => Ok(u32::from_be_bytes(raw.try_into().map_err(|_| BAD_TREE)?) as u64),
            8 => Ok(u64::from_be_bytes(raw.try_into().map_err(|_| BAD_TREE)?)),
            _ => Err(BAD_TREE),
        }
    };
    match (start, end) {
        (None, None) => Ok(()),
        (Some(lo), Some(hi)) if lo.len() == hi.len() => {
            let (lo, hi) = (addr(lo)?, addr(hi)?);
            if lo >= hi { return Err(BAD_TREE); }
            exclude(image, lo, hi - lo, "FDT initrd overlaps Image")
        }
        _ => Err(BAD_TREE),
    }
}

fn validate(blob: &[u8], image: &Range<u64>, affinity: u64) -> Check {
    let tree = Tree::open_checked(blob).ok_or(BAD_TREE)?;
    for (base, bytes) in tree.reservations() {
        exclude(image, base, bytes, "FDT /memreserve/ overlaps Image")?;
    }
    // The kernel's CPU IDs carry Aff2..Aff0. Never truncate Aff3 to match another CPU.
    if affinity > 0xff_ffff { return Err("Unsupported boot CPU affinity"); }
    let (mut cpus, mut reserved, mut chosen, mut matches) = (None, None, false, 0);
    let mut visit = |n: &Node| -> Check {
        if n.depth() == 1 {
            match n.name().split(|&b| b == b'@').next() {
                Some(b"chosen") => {
                    if chosen { return Err(BAD_TREE); }
                    chosen = true;
                    initrd(n, image)?;
                }
                Some(b"cpus") => {
                    let (address, size) = cells(n)?;
                    if cpus.is_some() || !n.enabled() || !(1..=2).contains(&address) || size != 0 { return Err(BAD_TREE); }
                    cpus = Some(4 * address as usize);
                }
                Some(b"reserved-memory") => {
                    let (address, size) = cells(n)?;
                    if reserved.is_some() || !(1..=2).contains(&address) || !(1..=2).contains(&size)
                        || cells(&n.parent().ok_or(BAD_TREE)?)? != (address, size)
                        || property(n, "ranges")? != Some(&[]) { return Err(BAD_TREE); }
                    reserved = Some((address, size));
                }
                _ => {}
            }
        }
        if n.depth() != 2 { return Ok(()); }
        let parent = n.parent().ok_or(BAD_TREE)?;
        let name = parent.name().split(|&b| b == b'@').next();
        if !matches!(name, Some(b"cpus" | b"reserved-memory")) { return Ok(()); }
        let is_memory = name == Some(b"reserved-memory");
        if let Some(status) = property(n, "status")? {
            let status = status.strip_suffix(&[0]).ok_or(BAD_TREE)?;
            if status.is_empty() || status.contains(&0) { return Err(BAD_TREE); }
            if !n.enabled() && !(is_memory && status == b"reserved") { return Ok(()); }
        }
        if is_memory {
            let (address, size) = reserved.ok_or(BAD_TREE)?;
            return reservation(n, address, size, image);
        }
        // A uniprocessor tree may lack enable-method. We never issue CPU_ON.
        if property(n, "device_type")? == Some(b"cpu\0") {
            let width = cpus.ok_or(BAD_TREE)?;
            let reg = property(n, "reg")?.ok_or(BAD_TREE)?;
            if reg.len() != width { return Err(BAD_TREE); }
            if reg == &affinity.to_be_bytes()[8 - width..] { matches += 1; }
        }
        Ok(())
    };
    let mut result = Ok(());
    if !tree.walk(|n| { result = visit(n); result.is_ok() }) { return Err(BAD_TREE); }
    result?;
    if matches != 1 { return Err("FDT boot CPU missing or ambiguous"); }
    Ok(())
}

/// The caller supplies a writable record, persistent map, copied tree and validated init in the loaded Image.
pub fn populate(info: &mut BootInfo, map: &mut [StatPhys; 2], payload: Range<u64>, heap: Range<u64>,
                frames: Range<u64>, tree: &[u8], affinity: u64, init: ProgramImage) -> Check {
    if payload.start >= heap.start || heap.is_empty() || frames.is_empty()
        || heap.end != frames.start || frames.end != payload.end
        || (payload.start | heap.start | frames.start | payload.end) & (PAGE - 1) != 0 {
        return Err("Invalid Image layout");
    }
    let inside = |start: u64, len: usize| start >= payload.start && len != 0
        && start.checked_add(len as u64).is_some_and(|end| end <= heap.start);
    let dt = tree.as_ptr() as u64;
    if dt & 7 != 0 || !inside(dt, tree.len()) { return Err("Invalid Image FDT range"); }
    if !inside(init.data as u64, init.len) { return Err("Invalid Image init range"); }
    validate(tree, &payload, affinity)?;

    // Only the final arena goes to the frame allocator. The kernel's own heap remains loader data.
    map[0] = StatPhys { kind: LOADER_DATA, index: 0, start: payload.start, pages: (frames.start - payload.start) / PAGE };
    map[1] = StatPhys { kind: CONVENTIONAL, index: 1, start: frames.start, pages: (frames.end - frames.start) / PAGE };
    let mut ids = [0; 8];
    ids[0] = affinity as u32;
    *info = handoff::base(init, heap.start as *mut u8, (heap.end - heap.start) as usize, map.as_ptr(), dt, 1, ids);
    info.memory_map_len = map.len();
    Ok(())
}
