// A page of the smallest items, with no heap: the loader's `list-after` keeps, from one pass over the boot disk's
// directory, the first N programs after the client's last one (000-KRN-0339). Free of the loader, for tests/page_host.rs.

/// At most N items in order; an item equal to one held (neither before the other) is held once.
pub struct Page<T: Copy, const N: usize> { items: [Option<T>; N], len: usize }

impl<T: Copy, const N: usize> Page<T, N> {
    pub const fn new() -> Self { Self { items: [None; N], len: 0 } }
    /// Offers `item`, ordered by `before`: held when it comes before the last one held or the page has room.
    pub fn offer(&mut self, item: T, before: impl Fn(&T, &T) -> bool) {
        let held = |i: usize, items: &[Option<T>; N]| items[i].unwrap_or(item);
        let at = (0..self.len).find(|&i| !before(&held(i, &self.items), &item)).unwrap_or(self.len);
        if at == N || (at < self.len && !before(&item, &held(at, &self.items))) { return; }
        let end = if self.len == N { N - 1 } else { self.len };
        self.items.copy_within(at..end, at + 1);
        self.items[at] = Some(item);
        self.len = (self.len + 1).min(N);
    }
    /// The items held, in order.
    pub fn items(&self) -> impl Iterator<Item = T> + '_ { self.items[..self.len].iter().flatten().copied() }
}
