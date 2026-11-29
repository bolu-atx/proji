//! Tests of the fixture: the seed, the count, unique IDs, the shape of the tree, the projects, the
//! statuses and the long titles. `bench_generate` is slow-machine safe but not part of the gate:
//! `cargo test --release --manifest-path probes/fixture/Cargo.toml -- --ignored --nocapture`.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use proji_fixture::{
    DEEPEST_LEVEL, ISSUE_COUNT, Issue, LARGEST_PARENT_CHILDREN, PROJECTS, STATUSES, StatusCategory,
    generate,
};

const SEED: u64 = 1;

fn children(issues: &[Issue]) -> HashMap<&str, usize> {
    let mut counts = HashMap::new();
    for issue in issues {
        if let Some(parent) = &issue.parent_id {
            *counts.entry(parent.as_str()).or_insert(0) += 1;
        }
    }
    counts
}

#[test]
fn the_same_seed_gives_the_same_issues() {
    assert_eq!(generate(SEED), generate(SEED));
}

#[test]
fn another_seed_gives_other_issues() {
    let (a, b) = (generate(1), generate(2));
    assert_ne!(a, b);
    assert_eq!(b.len(), ISSUE_COUNT);
}

#[test]
fn the_seed_is_pinned() {
    // A change here means that every probe's data changed. Change it on purpose only.
    let issues = generate(SEED);
    assert_eq!(issues[0].key, "APP-100");
    assert_eq!(issues[0].id, "10000");
    let checksum: usize = issues
        .iter()
        .map(|i| i.title.len() + i.status.len() + i.level as usize)
        .sum();
    assert_eq!(
        checksum, 373_649,
        "update the number if the generator changed on purpose"
    );
}

#[test]
fn makes_5000_issues_with_unique_numeric_ids_and_unique_keys() {
    let issues = generate(SEED);
    assert_eq!(issues.len(), 5_000);
    let ids: HashSet<_> = issues.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids.len(), issues.len());
    assert!(
        issues
            .iter()
            .all(|i| !i.id.is_empty() && i.id.bytes().all(|b| b.is_ascii_digit()))
    );
    let keys: HashSet<_> = issues.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(keys.len(), issues.len());
    assert!(issues.iter().all(|i| i.id != i.key));
}

#[test]
fn parents_exist_and_come_first() {
    let issues = generate(SEED);
    let mut seen = HashSet::new();
    for issue in &issues {
        if let Some(parent) = &issue.parent_id {
            assert!(
                seen.contains(parent.as_str()),
                "{} comes before its parent {parent}",
                issue.key
            );
        }
        seen.insert(issue.id.as_str());
    }
}

#[test]
fn the_tree_has_at_least_4_levels_and_levels_match_parents() {
    let issues = generate(SEED);
    let level: HashMap<_, _> = issues.iter().map(|i| (i.id.as_str(), i.level)).collect();
    for issue in &issues {
        let expected = issue.parent_id.as_deref().map_or(0, |p| level[p] + 1);
        assert_eq!(issue.level, expected, "{}", issue.key);
    }
    let deepest = issues.iter().map(|i| i.level).max().unwrap();
    assert!(deepest >= 3, "a tree needs 4 levels at least");
    assert!(deepest <= DEEPEST_LEVEL);
    assert!(
        issues
            .iter()
            .any(|i| i.parent_id.is_none() && i.issue_type == "Story"),
        "some issues have no parent"
    );
}

#[test]
fn one_parent_has_500_children_and_no_other_has_that_many() {
    let issues = generate(SEED);
    let counts = children(&issues);
    let big: Vec<_> = counts
        .iter()
        .filter(|(_, n)| **n == LARGEST_PARENT_CHILDREN)
        .collect();
    assert_eq!(big.len(), 1);
    assert_eq!(
        counts
            .values()
            .filter(|n| **n >= LARGEST_PARENT_CHILDREN)
            .count(),
        1
    );
    assert_eq!(counts.values().copied().max(), Some(500));
}

#[test]
fn has_several_projects_and_statuses_and_all_status_categories() {
    let issues = generate(SEED);
    let projects: HashSet<_> = issues.iter().map(|i| i.project.as_str()).collect();
    assert_eq!(projects.len(), PROJECTS.len());
    assert!(
        issues
            .iter()
            .all(|i| i.key.starts_with(&format!("{}-", i.project)))
    );
    let statuses: HashSet<_> = issues.iter().map(|i| i.status.as_str()).collect();
    assert_eq!(statuses.len(), STATUSES.len());
    for category in [
        StatusCategory::ToDo,
        StatusCategory::InProgress,
        StatusCategory::Done,
    ] {
        assert!(issues.iter().any(|i| i.status_category == category));
    }
    for issue in &issues {
        let (_, category) = STATUSES
            .iter()
            .find(|(name, _)| *name == issue.status)
            .unwrap();
        assert_eq!(*category, issue.status_category);
    }
}

#[test]
fn has_long_titles_and_no_empty_titles() {
    let issues = generate(SEED);
    assert!(issues.iter().all(|i| !i.title.is_empty()));
    let long = issues.iter().filter(|i| i.title.len() >= 140).count();
    assert!((100..1_500).contains(&long), "{long} long titles");
    assert!(issues.iter().any(|i| i.title.len() >= 200));
}

#[test]
#[ignore = "timing, run in release with --ignored"]
fn bench_generate() {
    let start = Instant::now();
    let issues = generate(SEED);
    let took = start.elapsed().as_secs_f64() * 1000.0;
    eprintln!("generate({SEED}): {} issues in {took:.2} ms", issues.len());
    assert!(took < 500.0, "{took:.1} ms is over the limit of 500 ms");
}

#[test]
fn updates_are_exact_repeatable_replacements_with_stable_identity() {
    let all = generate(SEED);
    for round in [1, 2, 17] {
        let updates = proji_fixture::updates(SEED, round);
        assert_eq!(updates, proji_fixture::updates(SEED, round));
        assert_eq!(updates.len(), 100);
        assert_eq!(
            updates.iter().map(|i| &i.id).collect::<HashSet<_>>().len(),
            100
        );
        for row in updates {
            let old = all.iter().find(|i| i.id == row.id).unwrap();
            assert_ne!(old.title, row.title);
            assert_ne!(old.status, row.status);
            assert_eq!(old.parent_id, row.parent_id);
            assert_eq!(old.key, row.key);
        }
    }
}
