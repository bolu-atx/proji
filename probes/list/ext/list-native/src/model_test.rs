//! Model oracle used only by parity tests, never by the probe app.
use crate::model::Model;
use nsh_core::prelude::*;
use std::collections::HashSet;
/// Test-only access to the real Rust model. The app must not call this module.
#[module]
pub struct ModelTest;
#[module]
impl ModelTest {
    /// Returns row IDs from the real model for comparison with the real TSX model.
    pub fn row_ids(
        seed: u32,
        layout: String,
        order: String,
        closed: bool,
        round: u32,
    ) -> Vec<String> {
        let mut issues = proji_fixture::generate(u64::from(seed));
        if round > 0 {
            for row in proji_fixture::updates(u64::from(seed), round) {
                let i = issues.iter().position(|i| i.id == row.id).unwrap();
                issues[i] = row;
            }
        }
        let model = Model::new(issues, &order);
        let open = if closed {
            HashSet::new()
        } else {
            model.nodes.iter().map(|n| n.issue.id.clone()).collect()
        };
        let groups = if closed {
            proji_fixture::STATUSES
                .iter()
                .map(|(s, _)| (*s).to_owned())
                .collect()
        } else {
            HashSet::new()
        };
        model
            .rows(&layout, &order, &open, &groups)
            .iter()
            .map(|r| model.id(r))
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{dataset, list_state::State, model::Row};
    #[test]
    fn hierarchy_order_missing_parents_and_counts() {
        let issues = dataset::issues("tiny");
        for (order, expected) in [
            ("key", vec!["1", "2", "4", "3", "5"]),
            ("reverse", vec!["5", "1", "3", "2", "4"]),
        ] {
            let m = Model::new(issues.clone(), order);
            let rows = m.rows(
                "tree",
                order,
                &m.by_id.keys().cloned().collect(),
                &HashSet::new(),
            );
            assert_eq!(rows.iter().map(|r| m.id(r)).collect::<Vec<_>>(), expected);
            assert_eq!(m.nodes[m.by_id["1"]].done, 1);
            assert_eq!(m.nodes[m.by_id["4"]].depth, 2);
            assert_eq!(
                m.rows("tree", order, &HashSet::new(), &HashSet::new())
                    .len(),
                2
            );
            let groups = m.rows("status", order, &HashSet::new(), &HashSet::new());
            assert_eq!(groups.len(), 8);
            assert_eq!(groups[0], Row::Header("To Do".into(), 2));
        }
        let mut issues = issues;
        issues[1].parent_id = Some("missing".into());
        assert!(Model::new(issues, "key").roots.contains(&1));
    }
    #[test]
    fn shuffle_is_stable_and_preserves_every_issue() {
        let a = ModelTest::row_ids(1, "tree".into(), "shuffle".into(), false, 0);
        assert_eq!(
            a,
            ModelTest::row_ids(1, "tree".into(), "shuffle".into(), false, 0)
        );
        assert_eq!(a.iter().collect::<HashSet<_>>().len(), 5000);
        assert_ne!(
            a,
            ModelTest::row_ids(1, "tree".into(), "key".into(), false, 0)
        );
    }
    #[test]
    fn updates_keep_selection_and_expansion_and_recount() {
        let mut s = State::new("full");
        s.command("select", "10020");
        let open = s.open.clone();
        let unchanged = s.model.nodes[4999].issue.clone();
        s.command("update", "");
        assert_eq!(s.selected.as_deref(), Some("10020"));
        assert_eq!(s.open, open);
        assert!(std::rc::Rc::ptr_eq(&unchanged, &s.model.nodes[4999].issue));
        let changed = s
            .model
            .nodes
            .iter()
            .filter(|n| n.issue.title.starts_with("Update 1:"))
            .count();
        assert_eq!(changed, 100);
        let parent = &s.model.nodes[0];
        assert_eq!(
            parent.done,
            parent
                .children
                .iter()
                .filter(|i| s.model.nodes[**i].issue.status_category
                    == proji_fixture::StatusCategory::Done)
                .count()
        );
    }
    #[test]
    fn each_update_round_changes_exactly_the_fixture_issues_and_their_groups() {
        let mut s = State::new("full");
        s.command("layout", "");
        let mut expected = proji_fixture::generate(1);
        for round in [1, 2] {
            s.command("update", "");
            for new in proji_fixture::updates(1, round) {
                let i = expected.iter().position(|e| e.id == new.id).unwrap();
                expected[i] = new;
            }
            assert!(s.model.nodes.iter().map(|n| &*n.issue).eq(&expected));
            let model = Model::new(expected.clone(), "key");
            let rows = model.rows("status", "key", &HashSet::new(), &HashSet::new());
            assert_eq!(s.rows, rows);
        }
    }
    #[test]
    fn an_update_that_moves_the_selected_issue_to_a_closed_group_opens_it() {
        let mut s = State::new("full");
        s.command("layout", "");
        s.command("select", "10020");
        let update = proji_fixture::updates(1, 1)
            .into_iter()
            .find(|i| i.id == "10020")
            .unwrap();
        s.command("close", &format!("status:{}", update.status));
        assert_eq!(s.selected.as_deref(), Some("10020"));
        s.command("update", "");
        assert_eq!(s.selected.as_deref(), Some("10020"));
        assert!(s.position().is_some());
    }
}
