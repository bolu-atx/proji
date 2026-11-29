//! Rust alone owns data, layout, order, expansion and selection in the Rust variant.
use crate::model::{Model, Row};
use std::collections::{HashMap, HashSet};
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct State {
    pub model: Model,
    pub rows: Vec<Row>,
    pub index_by_id: HashMap<String, usize>,
    pub open: HashSet<String>,
    pub closed: HashSet<String>,
    pub selected: Option<String>,
    pub layout: String,
    pub order: String,
    pub round: u32,
    pub dataset: String,
    pub revision: u64,
}
impl State {
    pub fn new(dataset: &str) -> Self {
        let model = Model::new(crate::dataset::issues(dataset), "key");
        let open = model
            .nodes
            .iter()
            .filter(|n| !n.children.is_empty())
            .map(|n| n.issue.id.clone())
            .collect();
        let selected = model.nodes.first().map(|n| n.issue.id.clone());
        let mut state = Self {
            model,
            open,
            closed: HashSet::new(),
            rows: vec![],
            index_by_id: HashMap::new(),
            selected,
            layout: "tree".into(),
            order: "key".into(),
            round: 0,
            dataset: dataset.into(),
            revision: 0,
        };
        state.refresh();
        state
    }
    pub fn refresh(&mut self) {
        self.revision += 1;
        self.rows = self
            .model
            .rows(&self.layout, &self.order, &self.open, &self.closed);
        self.index_by_id = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| (self.model.id(r), i))
            .collect();
    }
    pub fn position(&self) -> Option<usize> {
        self.selected
            .as_ref()
            .and_then(|id| self.index_by_id.get(id))
            .copied()
    }
    pub fn parent(&self, id: &str) -> bool {
        id.starts_with("status:")
            || (self.layout == "tree"
                && self
                    .model
                    .by_id
                    .get(id)
                    .is_some_and(|i| !self.model.nodes[*i].children.is_empty()))
    }
    pub fn is_open(&self, id: &str) -> bool {
        id.strip_prefix("status:")
            .map_or_else(|| self.open.contains(id), |s| !self.closed.contains(s))
    }
    pub fn set_open(&mut self, id: &str, open: bool) {
        if !self.parent(id) {
            return;
        }
        if let Some(status) = id.strip_prefix("status:") {
            if open {
                self.closed.remove(status);
            } else {
                self.closed.insert(status.into());
                if self
                    .selected
                    .as_ref()
                    .and_then(|s| self.model.by_id.get(s))
                    .is_some_and(|i| self.model.nodes[*i].issue.status == status)
                {
                    self.selected = Some(id.into());
                }
            }
        } else if open {
            self.open.insert(id.into());
        } else {
            self.open.remove(id);
            let mut node = self
                .selected
                .as_ref()
                .and_then(|s| self.model.by_id.get(s))
                .copied();
            while let Some(i) = node {
                if self.model.nodes[i].issue.id == id {
                    self.selected = Some(id.into());
                    break;
                }
                node = self.model.nodes[i].parent;
            }
        }
        self.refresh();
    }
    pub fn command(&mut self, command: &str, arg: &str) {
        let id = self.selected.clone().unwrap_or_default();
        match command {
            "reload" => {
                *self = State::new(&self.dataset);
            }
            "move" => {
                if !self.rows.is_empty() {
                    let at = self.position().map_or(0, |i| {
                        (i as i32 + arg.parse::<i32>().unwrap_or(0))
                            .clamp(0, self.rows.len() as i32 - 1) as usize
                    });
                    self.selected = Some(self.model.id(&self.rows[at]));
                }
            }
            "select" => {
                if self.index_by_id.contains_key(arg) {
                    self.selected = Some(arg.into());
                }
            }
            "toggle" => {
                let target = if arg.is_empty() { &id } else { arg };
                self.set_open(target, !self.is_open(target));
            }
            "open" => self.set_open(arg, true),
            "close" => self.set_open(arg, false),
            "right" => {
                if self.parent(&id) {
                    if !self.is_open(&id) {
                        self.set_open(&id, true);
                    } else if let Some(next) = self.position().and_then(|i| self.rows.get(i + 1)) {
                        self.selected = Some(self.model.id(next));
                    }
                }
            }
            "left" => {
                if self.parent(&id) && self.is_open(&id) {
                    self.set_open(&id, false);
                } else if let Some(i) = self.model.by_id.get(&id) {
                    let node = &self.model.nodes[*i];
                    self.selected = if self.layout == "status" {
                        Some(format!("status:{}", node.issue.status))
                    } else {
                        node.parent
                            .map(|p| self.model.nodes[p].issue.id.clone())
                            .or(self.selected.clone())
                    };
                }
            }
            "layout" => {
                self.layout = if self.layout == "tree" {
                    "status"
                } else {
                    "tree"
                }
                .into();
                if self.layout == "tree" && id.starts_with("status:") {
                    self.selected = self
                        .model
                        .nodes
                        .iter()
                        .find(|n| n.issue.status == id[7..])
                        .map(|n| n.issue.id.clone());
                }
                self.expose();
                self.refresh();
            }
            "reorder" => {
                self.order = match self.order.as_str() {
                    "key" => "reverse",
                    "reverse" => "shuffle",
                    _ => "key",
                }
                .into();
                let issues: Vec<_> = self.model.nodes.iter().map(|n| n.issue.clone()).collect();
                self.model = Model::new(issues, &self.order);
                self.refresh();
            }
            "update" => {
                self.round += 1;
                let updates = proji_fixture::updates(1, self.round);
                let mut issues: Vec<_> = self.model.nodes.iter().map(|n| n.issue.clone()).collect();
                for issue in updates {
                    if let Some(i) = self.model.by_id.get(&issue.id) {
                        issues[*i] = issue.into();
                    }
                }
                self.model = Model::new(issues, &self.order);
                self.expose();
                self.refresh();
            }
            _ => (),
        }
    }
    fn expose(&mut self) {
        if let Some(i) = self
            .selected
            .as_ref()
            .and_then(|s| self.model.by_id.get(s))
            .copied()
        {
            if self.layout == "status" {
                self.closed.remove(&self.model.nodes[i].issue.status);
            } else {
                let mut p = self.model.nodes[i].parent;
                while let Some(i) = p {
                    self.open.insert(self.model.nodes[i].issue.id.clone());
                    p = self.model.nodes[i].parent;
                }
            }
        }
    }
}
