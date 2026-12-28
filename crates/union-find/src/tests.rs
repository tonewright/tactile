// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;

#[test]
fn a_set_is_named_by_its_lowest_item_whatever_the_order_of_the_joins() {
    let mut forward = UnionFind::new(6);
    let mut backward = UnionFind::new(6);
    for (a, b) in [(4, 2), (2, 5), (5, 3)] {
        forward.join(a, b);
    }
    for (a, b) in [(3, 5), (5, 2), (2, 4)] {
        backward.join(a, b);
    }
    assert_eq!(forward.roots(), vec![0, 1, 2, 2, 2, 2]);
    assert_eq!(backward.roots(), forward.roots());
}

#[test]
fn joining_is_transitive_and_leaves_the_rest_apart() {
    let mut sets = UnionFind::new(5);
    sets.join(0, 1);
    sets.join(1, 2);
    assert_eq!(sets.root(2), 0);
    assert_ne!(sets.root(3), sets.root(0));
    assert_ne!(sets.root(3), sets.root(4));
    assert!(sets.together(2, 1));
    assert!(!sets.together(3, 4));
}

#[test]
fn sets_lists_each_set_once_in_order() {
    let mut sets = UnionFind::new(6);
    sets.join(4, 1);
    sets.join(5, 0);
    assert_eq!(sets.sets(), vec![vec![0, 5], vec![1, 4], vec![2], vec![3]]);
}
