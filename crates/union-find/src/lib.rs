// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! Items `0..n` joined into sets. A set is named by its lowest item, so a name never depends on the order of the joins.

#[derive(Clone)]
pub struct UnionFind(Vec<usize>);

impl UnionFind {
    /// `n` items, each a set of its own.
    pub fn new(n: usize) -> Self {
        Self((0..n).collect())
    }

    /// The lowest item of `i`'s set.
    pub fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    /// Makes the sets of `a` and `b` one.
    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        if a != b {
            self.0[a.max(b)] = a.min(b);
        }
    }

    /// Whether `a` and `b` are in one set.
    pub fn together(&mut self, a: usize, b: usize) -> bool {
        self.root(a) == self.root(b)
    }

    /// The root of every item.
    pub fn roots(&mut self) -> Vec<usize> {
        (0..self.0.len()).map(|i| self.root(i)).collect()
    }

    /// Each set's items, in order, the sets in the order of their lowest items.
    pub fn sets(&mut self) -> Vec<Vec<usize>> {
        let mut by_root: Vec<Vec<usize>> = vec![Vec::new(); self.0.len()];
        for i in 0..self.0.len() {
            let r = self.root(i);
            by_root[r].push(i);
        }
        by_root.into_iter().filter(|s| !s.is_empty()).collect()
    }
}

#[cfg(test)]
mod tests;
