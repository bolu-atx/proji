//! Plain issue hierarchy and rows, shared by the Rust view and its parity tests.
use proji_fixture::{Issue, STATUSES};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Node {
    pub issue: Rc<Issue>,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub depth: u32,
    pub done: usize,
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Row {
    Issue(usize),
    Header(String, usize),
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Model {
    pub nodes: Vec<Node>,
    pub by_id: HashMap<String, usize>,
    pub roots: Vec<usize>,
}
fn hash(id: &str) -> u32 {
    id.bytes()
        .fold(2166136261, |h, c| (h ^ u32::from(c)).wrapping_mul(16777619))
}
fn ordered(rows: &mut [usize], nodes: &[Node], order: &str) {
    match order {
        "reverse" => rows.reverse(),
        "shuffle" => rows.sort_by_key(|i| hash(&nodes[*i].issue.id)),
        _ => (),
    }
}
impl Model {
    pub fn new(issues: Vec<impl Into<Rc<Issue>>>, order: &str) -> Self {
        let issues: Vec<Rc<Issue>> = issues.into_iter().map(Into::into).collect();
        let by_id: HashMap<_, _> = issues
            .iter()
            .enumerate()
            .map(|(i, r)| (r.id.clone(), i))
            .collect();
        let mut nodes: Vec<Node> = issues
            .into_iter()
            .map(|issue| Node {
                parent: issue
                    .parent_id
                    .as_ref()
                    .and_then(|id| by_id.get(id).copied()),
                issue,
                children: vec![],
                depth: 0,
                done: 0,
            })
            .collect();
        let mut roots = vec![];
        for i in 0..nodes.len() {
            if let Some(p) = nodes[i].parent {
                nodes[p].children.push(i);
            } else {
                roots.push(i);
            }
        }
        ordered(&mut roots, &nodes, order);
        for i in 0..nodes.len() {
            let mut kids = std::mem::take(&mut nodes[i].children);
            ordered(&mut kids, &nodes, order);
            nodes[i].done = kids
                .iter()
                .filter(|k| nodes[**k].issue.status_category == proji_fixture::StatusCategory::Done)
                .count();
            nodes[i].children = kids;
            let mut p = nodes[i].parent;
            while let Some(parent) = p {
                nodes[i].depth += 1;
                p = nodes[parent].parent;
            }
        }
        Self {
            nodes,
            by_id,
            roots,
        }
    }
    pub fn id(&self, row: &Row) -> String {
        match row {
            Row::Issue(i) => self.nodes[*i].issue.id.clone(),
            Row::Header(s, _) => format!("status:{s}"),
        }
    }
    pub fn rows(
        &self,
        layout: &str,
        order: &str,
        open: &HashSet<String>,
        closed: &HashSet<String>,
    ) -> Vec<Row> {
        let mut rows = vec![];
        if layout == "tree" {
            fn walk(m: &Model, ids: &[usize], open: &HashSet<String>, out: &mut Vec<Row>) {
                for i in ids {
                    out.push(Row::Issue(*i));
                    if open.contains(&m.nodes[*i].issue.id) {
                        walk(m, &m.nodes[*i].children, open, out);
                    }
                }
            }
            walk(self, &self.roots, open, &mut rows);
        } else {
            let mut names: Vec<String> = STATUSES.iter().map(|(s, _)| (*s).to_owned()).collect();
            for node in &self.nodes {
                if !names.contains(&node.issue.status) {
                    names.push(node.issue.status.clone());
                }
            }
            for status in names {
                let mut group: Vec<usize> = self
                    .nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| n.issue.status == status)
                    .map(|(i, _)| i)
                    .collect();
                if group.is_empty() {
                    continue;
                }
                rows.push(Row::Header(status.clone(), group.len()));
                if !closed.contains(&status) {
                    ordered(&mut group, &self.nodes, order);
                    rows.extend(group.into_iter().map(Row::Issue));
                }
            }
        }
        rows
    }
}
