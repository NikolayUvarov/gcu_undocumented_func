//! `std::collections` (`BTreeMap`, `BTreeSet`, `BinaryHeap`, `LinkedList`, `VecDeque`, plus SipHash-1-3-seeded
//! open-addressing `HashMap` and `HashSet` over `getrandom`) (650-DEV-0004).

pub use alloc::collections::{btree_map, btree_set, binary_heap, linked_list, vec_deque};
pub use alloc::collections::{BTreeMap, BTreeSet, BinaryHeap, LinkedList, VecDeque};
use alloc::vec::Vec;
use core::borrow::Borrow;
use core::ffi::c_void;
use core::fmt;
use core::hash::{BuildHasher, Hash, Hasher};
use core::mem;
use core::ops::Index;
use crate::pal;

pub struct SipHasher13 {
    v0: u64,
    v1: u64,
    v2: u64,
    v3: u64,
}

impl SipHasher13 {
    pub const fn new_with_keys(k0: u64, k1: u64) -> Self {
        Self {
            v0: k0 ^ 0x736f6d6570736575,
            v1: k1 ^ 0x646f72616e646f6d,
            v2: k0 ^ 0x6c7967656e657261,
            v3: k1 ^ 0x7465646279746573,
        }
    }

    #[inline]
    fn round(&mut self) {
        self.v0 = self.v0.wrapping_add(self.v1);
        self.v1 = self.v1.rotate_left(13) ^ self.v0;
        self.v0 = self.v0.rotate_left(32);
        self.v2 = self.v2.wrapping_add(self.v3);
        self.v3 = self.v3.rotate_left(16) ^ self.v2;
        self.v0 = self.v0.wrapping_add(self.v3);
        self.v3 = self.v3.rotate_left(21) ^ self.v0;
        self.v2 = self.v2.wrapping_add(self.v1);
        self.v1 = self.v1.rotate_left(17) ^ self.v2;
        self.v2 = self.v2.rotate_left(32);
    }
}

impl Hasher for SipHasher13 {
    fn write(&mut self, bytes: &[u8]) {
        let mut i = 0usize;
        while i + 8 <= bytes.len() {
            let m = u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
            self.v3 ^= m;
            self.round();
            self.v0 ^= m;
            i += 8;
        }
        let mut tail = ((bytes.len() & 0xff) as u64) << 56;
        for (shift, &b) in bytes[i..].iter().enumerate() {
            tail |= (b as u64) << (shift * 8);
        }
        self.v3 ^= tail;
        self.round();
        self.v0 ^= tail;
    }

    fn finish(&self) -> u64 {
        let mut h = Self { v0: self.v0, v1: self.v1, v2: self.v2 ^ 0xff, v3: self.v3 };
        h.round();
        h.round();
        h.round();
        h.v0 ^ h.v1 ^ h.v2 ^ h.v3
    }
}

#[derive(Clone)]
pub struct RandomState {
    k0: u64,
    k1: u64,
}

impl RandomState {
    pub fn new() -> Self {
        let mut seed = [0u8; 16];
        let got = unsafe { pal::getrandom(seed.as_mut_ptr() as *mut c_void, seed.len(), 0) };
        if got != 16 {
            seed = *b"MIND_POSIX_HASH!";
        }
        Self {
            k0: u64::from_le_bytes(seed[0..8].try_into().unwrap()),
            k1: u64::from_le_bytes(seed[8..16].try_into().unwrap()),
        }
    }
}

impl Default for RandomState {
    fn default() -> Self {
        Self::new()
    }
}

impl BuildHasher for RandomState {
    type Hasher = SipHasher13;
    fn build_hasher(&self) -> SipHasher13 {
        SipHasher13::new_with_keys(self.k0, self.k1)
    }
}

enum Slot<K, V> {
    Empty,
    Tombstone,
    Occupied { hash: u64, key: K, val: V },
}

pub struct HashMap<K, V, S = RandomState> {
    slots: Vec<Slot<K, V>>,
    len: usize,
    used: usize,
    hasher: S,
}

impl<K, V> HashMap<K, V, RandomState> {
    pub fn new() -> Self {
        Self::with_hasher(RandomState::new())
    }

    pub fn with_capacity(capacity: usize) -> Self {
        let mut m = Self::new();
        if capacity > 0 {
            let cap = capacity.saturating_mul(2).max(8).next_power_of_two();
            m.slots.reserve(cap);
            m.slots.resize_with(cap, || Slot::Empty);
        }
        m
    }
}

impl<K, V> Default for HashMap<K, V, RandomState> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V, S> HashMap<K, V, S> {
    pub const fn with_hasher(hash_builder: S) -> Self {
        Self { slots: Vec::new(), len: 0, used: 0, hasher: hash_builder }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn clear(&mut self) {
        for s in &mut self.slots {
            *s = Slot::Empty;
        }
        self.len = 0;
        self.used = 0;
    }

    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.slots.iter().filter_map(|s| match s {
            Slot::Occupied { key, val, .. } => Some((key, val)),
            _ => None,
        })
    }

    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.iter().map(|(k, _)| k)
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.iter().map(|(_, v)| v)
    }
}

impl<K: Eq + Hash, V, S: BuildHasher> HashMap<K, V, S> {
    fn hash_key<Q: Hash + ?Sized>(&self, k: &Q) -> u64 {
        let mut h = self.hasher.build_hasher();
        k.hash(&mut h);
        h.finish()
    }

    pub fn reserve(&mut self, additional: usize) {
        let target = (self.len + additional).saturating_mul(2).max(8).next_power_of_two();
        if target > self.slots.len() || self.used * 10 >= self.slots.len().max(1) * 7 {
            self.rehash(target.max(self.slots.len() * 2).max(8));
        }
    }

    fn rehash(&mut self, new_cap: usize) {
        let cap = new_cap.next_power_of_two();
        let mut fresh = Vec::with_capacity(cap);
        fresh.resize_with(cap, || Slot::Empty);
        let old = mem::replace(&mut self.slots, fresh);
        self.len = 0;
        self.used = 0;
        for slot in old {
            if let Slot::Occupied { hash, key, val } = slot {
                self.insert_hashed(hash, key, val);
            }
        }
    }

    fn insert_hashed(&mut self, hash: u64, key: K, val: V) -> Option<V> {
        let mask = self.slots.len() - 1;
        let mut idx = (hash as usize) & mask;
        let mut first_tomb: Option<usize> = None;
        loop {
            match &mut self.slots[idx] {
                Slot::Empty => {
                    let dst = first_tomb.unwrap_or(idx);
                    if first_tomb.is_none() {
                        self.used += 1;
                    }
                    self.slots[dst] = Slot::Occupied { hash, key, val };
                    self.len += 1;
                    return None;
                }
                Slot::Tombstone => {
                    if first_tomb.is_none() {
                        first_tomb = Some(idx);
                    }
                }
                Slot::Occupied { hash: h, key: k, val: existing } => {
                    if *h == hash && *k == key {
                        return Some(mem::replace(existing, val));
                    }
                }
            }
            idx = (idx + 1) & mask;
        }
    }

    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if self.slots.is_empty() || (self.used + 1) * 10 >= self.slots.len() * 7 {
            let next = (self.slots.len() * 2).max(8);
            self.rehash(next);
        }
        let hash = self.hash_key(&key);
        self.insert_hashed(hash, key, value)
    }

    pub fn get<Q>(&self, k: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        if self.slots.is_empty() {
            return None;
        }
        let hash = self.hash_key(k);
        let mask = self.slots.len() - 1;
        let mut idx = (hash as usize) & mask;
        loop {
            match &self.slots[idx] {
                Slot::Empty => return None,
                Slot::Tombstone => {}
                Slot::Occupied { hash: h, key, val } => {
                    if *h == hash && key.borrow() == k {
                        return Some(val);
                    }
                }
            }
            idx = (idx + 1) & mask;
        }
    }

    pub fn get_mut<Q>(&mut self, k: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        if self.slots.is_empty() {
            return None;
        }
        let hash = self.hash_key(k);
        let mask = self.slots.len() - 1;
        let mut idx = (hash as usize) & mask;
        loop {
            match &self.slots[idx] {
                Slot::Empty => return None,
                Slot::Tombstone => {}
                Slot::Occupied { hash: h, key, .. } if *h == hash && key.borrow() == k => {
                    if let Slot::Occupied { val, .. } = &mut self.slots[idx] {
                        return Some(val);
                    }
                    unreachable!()
                }
                Slot::Occupied { .. } => {}
            }
            idx = (idx + 1) & mask;
        }
    }

    pub fn contains_key<Q>(&self, k: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.get(k).is_some()
    }

    pub fn remove<Q>(&mut self, k: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        if self.slots.is_empty() {
            return None;
        }
        let hash = self.hash_key(k);
        let mask = self.slots.len() - 1;
        let mut idx = (hash as usize) & mask;
        loop {
            match &self.slots[idx] {
                Slot::Empty => return None,
                Slot::Tombstone => {}
                Slot::Occupied { hash: h, key, .. } if *h == hash && key.borrow() == k => {
                    let prev = mem::replace(&mut self.slots[idx], Slot::Tombstone);
                    self.len -= 1;
                    if let Slot::Occupied { val, .. } = prev {
                        return Some(val);
                    }
                }
                Slot::Occupied { .. } => {}
            }
            idx = (idx + 1) & mask;
        }
    }
}

impl<K, Q, V, S> Index<&Q> for HashMap<K, V, S>
where
    K: Eq + Hash + Borrow<Q>,
    Q: Eq + Hash + ?Sized,
    S: BuildHasher,
{
    type Output = V;
    fn index(&self, key: &Q) -> &V {
        self.get(key).expect("no entry found for key")
    }
}

impl<K: fmt::Debug, V: fmt::Debug, S> fmt::Debug for HashMap<K, V, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

pub struct HashSet<T, S = RandomState> {
    map: HashMap<T, (), S>,
}

impl<T> HashSet<T, RandomState> {
    pub fn new() -> Self {
        Self { map: HashMap::new() }
    }
}

impl<T> Default for HashSet<T, RandomState> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Eq + Hash, S: BuildHasher> HashSet<T, S> {
    pub fn insert(&mut self, value: T) -> bool {
        self.map.insert(value, ()).is_none()
    }

    pub fn contains<Q>(&self, value: &Q) -> bool
    where
        T: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.map.contains_key(value)
    }

    pub fn remove<Q>(&mut self, value: &Q) -> bool
    where
        T: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.map.remove(value).is_some()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.map.keys()
    }
}
