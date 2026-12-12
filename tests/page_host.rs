//! common/page.rs: `list-after`'s pages hold every program once, in order, however many the disk has (000-KRN-0339).
#[path = "../common/page.rs"] mod page;
use page::Page;

/// Pages of 4 after each last item, as a client asks the loader: (name, size) pairs in the order of names, then sizes.
fn pages(all: &[(&'static str, u64)]) -> Vec<(&'static str, u64)> {
    let mut got = Vec::new();
    let mut after = ("", 0);
    loop {
        let mut page: Page<(&str, u64), 4> = Page::new();
        for &item in all.iter().filter(|&&item| item > after) { page.offer(item, |a, b| a < b); }
        got.extend(page.items());
        if page.items().count() < 4 { return got; }
        after = *got.last().unwrap();
    }
}

#[test]
fn every_item_once_in_order() {
    let mut all: Vec<(&str, u64)> = vec![("shell", 9), ("clock", 3), ("zz", 1), ("a", 5), ("clock", 2), ("m", 7), ("b", 1), ("q", 4), ("e", 6)];
    let got = pages(&all);
    all.sort();
    assert_eq!(got, all);
}

#[test]
fn a_full_last_page_ends_with_an_empty_one() {
    let all = [("a", 1), ("b", 1), ("c", 1), ("d", 1), ("e", 1), ("f", 1), ("g", 1), ("h", 1)];
    assert_eq!(pages(&all), all.to_vec());
}

#[test]
fn equal_items_are_held_once() {
    let all = [("dup", 4), ("dup", 4), ("x", 1), ("dup", 4)];
    assert_eq!(pages(&all), vec![("dup", 4), ("x", 1)]);
}

#[test]
fn more_than_the_old_bound() {
    let names: Vec<String> = (0..300).map(|i| format!("prog{:03}", (i * 7) % 300)).collect();
    let all: Vec<(&'static str, u64)> = names.iter().map(|n| (&*n.clone().leak(), 100)).collect();
    let got = pages(&all);
    assert_eq!(got.len(), 300);
    assert!(got.windows(2).all(|w| w[0] < w[1]), "in order, none twice");
}

#[test]
fn an_empty_disk_gives_an_empty_page() {
    assert!(pages(&[]).is_empty());
}
