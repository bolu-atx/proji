//! The blocker links, and which links touch each issue.

use std::collections::HashSet;

use crate::rng::Rng;

/// How many blocker links the probe makes.
pub const LINK_COUNT: usize = 2_000;

/// Blocked-by links: `pairs` holds `(blocker, blocked)` issue indexes. `touching[issue]` holds the
/// indexes of every link that starts or ends at it, so a frame reads the links of its visible rows
/// only.
#[derive(Debug, Clone, PartialEq)]
pub struct Links {
    /// Each link, once, as `(blocker, blocked)`.
    pub pairs: Vec<(usize, usize)>,
    /// For each issue, the indexes of the links that touch it.
    touching: Vec<Vec<u32>>,
}

/// Makes `count` distinct links between `issues` different issues, the same for the same seed. A
/// link from an issue to itself is never made.
pub fn generate(count: usize, issues: usize, seed: u64) -> Links {
    let mut rng = Rng::new(seed);
    let mut seen = HashSet::with_capacity(count);
    let mut pairs = Vec::with_capacity(count);
    // No link repeats, so the loop always ends: there are more pairs than the probe asks for.
    while pairs.len() < count && issues > 1 {
        let blocker = rng.below(issues);
        let blocked = rng.below(issues);
        if blocker != blocked && seen.insert((blocker, blocked)) {
            pairs.push((blocker, blocked));
        }
    }
    let mut touching = vec![Vec::new(); issues];
    for (index, (blocker, blocked)) in pairs.iter().enumerate() {
        touching[*blocker].push(index as u32);
        touching[*blocked].push(index as u32);
    }
    Links { pairs, touching }
}

impl Links {
    /// The indexes of the links that start or end at `issue`.
    pub fn of(&self, issue: usize) -> &[u32] {
        &self.touching[issue]
    }
}

/// Links over known pairs, for the tests only.
#[cfg(test)]
pub(crate) fn from_pairs(pairs: Vec<(usize, usize)>, issues: usize) -> Links {
    let mut touching = vec![Vec::new(); issues];
    for (index, (blocker, blocked)) in pairs.iter().enumerate() {
        touching[*blocker].push(index as u32);
        touching[*blocked].push(index as u32);
    }
    Links { pairs, touching }
}
