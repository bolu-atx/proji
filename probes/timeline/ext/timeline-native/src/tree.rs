//! The saved issue tree, built once. A flattening is made once for each open state, not for every
//! scroll or zoom query.

use std::collections::HashSet;

use proji_fixture::Issue;

/// The parent and child indexes of the issues. `proji-fixture` puts a parent before its children,
/// so one pass is enough.
#[derive(Debug, Clone, PartialEq)]
pub struct Tree {
    /// The children of each issue, in the fixture's order.
    pub children: Vec<Vec<usize>>,
    /// The issues with no parent.
    pub roots: Vec<usize>,
    /// The parent of each issue, if it has one.
    pub parent: Vec<Option<usize>>,
}

impl Tree {
    /// Builds the tree from issues whose parents come first. An unknown parent makes the issue a root.
    pub fn build(issues: &[Issue]) -> Self {
        let mut by_id = std::collections::HashMap::with_capacity(issues.len());
        for (index, issue) in issues.iter().enumerate() {
            by_id.insert(issue.id.as_str(), index);
        }
        let mut children = vec![Vec::new(); issues.len()];
        let mut parent = vec![None; issues.len()];
        let mut roots = Vec::new();
        for (index, issue) in issues.iter().enumerate() {
            match issue
                .parent_id
                .as_deref()
                .and_then(|id| by_id.get(id).copied())
            {
                Some(at) => {
                    children[at].push(index);
                    parent[index] = Some(at);
                }
                None => roots.push(index),
            }
        }
        Tree {
            children,
            roots,
            parent,
        }
    }

    /// The issue indexes that show, in tree order: every root, and the children of a row that is
    /// open, depth first.
    pub fn flatten(&self, open: &HashSet<usize>) -> Vec<usize> {
        let mut rows = Vec::with_capacity(self.children.len());
        let mut stack: Vec<usize> = self.roots.iter().rev().copied().collect();
        while let Some(index) = stack.pop() {
            rows.push(index);
            if open.contains(&index) {
                stack.extend(self.children[index].iter().rev().copied());
            }
        }
        rows
    }

    /// Whether the issue has children, so its row opens and closes.
    pub fn has_children(&self, index: usize) -> bool {
        !self.children[index].is_empty()
    }

    /// A number that names a set of open issues: the same set always gives the same number, in any
    /// order. The flattening is kept while the number stays the same.
    pub fn signature(open: &HashSet<usize>) -> u64 {
        let mut sorted: Vec<usize> = open.iter().copied().collect();
        sorted.sort_unstable();
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for index in sorted {
            hash ^= index as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }
}
