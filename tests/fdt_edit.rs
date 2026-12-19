//! Device trees edited for host tests (100004-KRN-0366, 100004-MOB-0035): a property set or dropped, or a child added, by
//! the node's unit name, and the tree written again. Included by the binding tests; not a test of its own.
#![allow(dead_code)]
use crate::fdt;
use std::collections::HashMap;

pub fn be(d: &[u8], at: usize) -> u32 { u32::from_be_bytes(d[at..at + 4].try_into().unwrap()) }
pub fn pad(v: &mut Vec<u8>) { while v.len() % 4 != 0 { v.push(0); } }

/// A change to a tree: a property of the named node set or dropped, or a child added under the named node.
pub enum Edit { Set(&'static str, &'static str, Vec<u8>), Drop(&'static str, &'static str), Child(&'static str, &'static str, Vec<(&'static str, Vec<u8>)>) }
pub fn text(s: &str) -> Vec<u8> { let mut v = s.as_bytes().to_vec(); v.push(0); v }
pub fn cells(c: &[u32]) -> Vec<u8> { c.iter().flat_map(|x| x.to_be_bytes()).collect() }

/// The tree written again with `edits` applied (nodes named by their unit name).
pub fn edit(blob: &[u8], edits: &[Edit]) -> Vec<u8> {
    let (off_struct, off_strings, off_rsv) = (be(blob, 8) as usize, be(blob, 12) as usize, be(blob, 16) as usize);
    let mut strings = blob[off_strings..off_strings + be(blob, 32) as usize].to_vec();
    let mut index: HashMap<String, u32> = HashMap::new();
    let mut name_at = |strings: &mut Vec<u8>, name: &str| -> u32 {
        let mut at = 0;
        while at < strings.len() { let end = at + strings[at..].iter().position(|&b| b == 0).unwrap(); if &strings[at..end] == name.as_bytes() { return at as u32; } at = end + 1; }
        let at = strings.len() as u32; strings.extend_from_slice(name.as_bytes()); strings.push(0); index.insert(name.into(), at); at
    };
    let mut out = Vec::new();
    let mut stack: Vec<String> = vec![];
    let mut p = off_struct;
    let prop = |out: &mut Vec<u8>, at: u32, v: &[u8]| { out.extend(3u32.to_be_bytes()); out.extend((v.len() as u32).to_be_bytes()); out.extend(at.to_be_bytes()); out.extend_from_slice(v); pad(out); };
    loop {
        let t = be(blob, p); p += 4;
        match t {
            1 => {
                let end = p + blob[p..].iter().position(|&b| b == 0).unwrap();
                let name = String::from_utf8(blob[p..end].to_vec()).unwrap();
                out.extend(1u32.to_be_bytes()); out.extend_from_slice(&blob[p..=end]); pad(&mut out);
                p = (end + 4) & !3;
                stack.push(name);
            }
            2 => {
                let here = stack.pop().unwrap();
                for e in edits {
                    if let Edit::Child(parent, child, props) = e {
                        if *parent == here {
                            out.extend(1u32.to_be_bytes()); out.extend_from_slice(child.as_bytes()); out.push(0); pad(&mut out);
                            for (n, v) in props { let at = name_at(&mut strings, n); prop(&mut out, at, v); }
                            out.extend(2u32.to_be_bytes());
                        }
                    }
                }
                // A property set on a node that lacked it is added at its end.
                for e in edits {
                    if let Edit::Set(node, n, v) = e {
                        if *node == here && !node_has(blob, off_struct, off_strings, node, n) { let at = name_at(&mut strings, n); prop(&mut out, at, v); }
                    }
                }
                out.extend(2u32.to_be_bytes());
            }
            3 => {
                let (len, at) = (be(blob, p) as usize, be(blob, p + 4));
                let value = &blob[p + 8..p + 8 + len];
                p = (p + 8 + len + 3) & !3;
                let end = off_strings + at as usize;
                let name = std::str::from_utf8(&blob[end..end + blob[end..].iter().position(|&b| b == 0).unwrap()]).unwrap();
                let here = stack.last().map(String::as_str).unwrap_or("");
                let mut v = Some(value.to_vec());
                for e in edits {
                    match e { Edit::Set(node, n, nv) if *node == here && *n == name => v = Some(nv.clone()), Edit::Drop(node, n) if *node == here && *n == name => v = None, _ => {} }
                }
                if let Some(v) = v { prop(&mut out, at, &v); }
            }
            4 => {}
            9 => { out.extend(9u32.to_be_bytes()); break; }
            _ => panic!("token {t}"),
        }
    }
    let rsv = &blob[off_rsv..off_struct];
    let struct_at = 40 + rsv.len();
    let strings_at = struct_at + out.len();
    let total = strings_at + strings.len();
    let mut b = Vec::new();
    for w in [0xd00d_feed, total as u32, struct_at as u32, strings_at as u32, 40, 17, 16, 0, strings.len() as u32, out.len() as u32] { b.extend(w.to_be_bytes()); }
    b.extend_from_slice(rsv); b.extend(out); b.extend(strings);
    b
}

pub fn node_has(blob: &[u8], off_struct: usize, off_strings: usize, node: &str, name: &str) -> bool {
    let tree = fdt::Tree::open(blob).unwrap();
    let _ = (off_struct, off_strings);
    tree.find(|n| n.name() == node.as_bytes()).is_some_and(|n| n.has(name))
}

