//! The timeline's data and the queries TSX makes: the open rows, one frame, and the scroll offset a
//! zoom, a pan or "today" needs. Rust owns all the data logic; TSX draws and takes input.

use std::collections::{HashMap, HashSet};

use nsh_core::prelude::*;
use proji_fixture::Issue;

use crate::dates::{self, Display};
use crate::day::Day;
use crate::draw::{self, Frame};
use crate::links::{self, Links};
use crate::rows::{self, Row};
use crate::tree::Tree;
use crate::zoom::Zoom;

/// The fixed seed of the probe's dates and blocker links.
pub const SEED: u64 = 1;

/// The fixed today: 2026-06-15, so no test depends on the machine's clock.
pub const TODAY_YMD: (i32, u32, u32) = (2026, 6, 15);

/// The fixed today.
pub fn today() -> Day {
    Day::from_ymd(TODAY_YMD.0, TODAY_YMD.1, TODAY_YMD.2).expect("the fixed today is a real day")
}

/// What TSX asks a frame for: the zoom, the visible rows and days, the selection, and whether every
/// blocker line shows.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct FrameQuery {
    /// The zoom level's name.
    pub zoom: String,
    /// The first open row near the viewport.
    pub first_row: u32,
    /// How many rows to draw from there.
    pub row_count: u32,
    /// The horizontal scroll offset, in points.
    pub offset: f32,
    /// The date lane's width, in points.
    pub width: f32,
    /// The selected issue's ID, if one is selected.
    pub selected: Option<String>,
    /// Whether every visible row's blocker lines show, not only the selected issue's.
    pub show_all_blockers: bool,
}

/// The result of a zoom: the new level and the horizontal offset that keeps the anchor in place.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ZoomResult {
    /// The new zoom's name.
    pub zoom: String,
    /// The scroll offset to use, in points.
    pub offset: f32,
}

/// The probe's saved data, its open rows, and the frame queries over them. One per window; it keeps
/// no shared global state, so two timelines in one process cannot see each other's data.
#[class]
pub struct Timeline {
    issues: Vec<Issue>,
    displays: Vec<Display>,
    tree: Tree,
    links: Links,
    by_id: HashMap<String, usize>,
    today: Day,
    first_day: Day,
    days: i32,
    /// The flattening kept for the current open state: its signature, its rows and each issue's
    /// position in it.
    open_key: u64,
    open_rows: Vec<usize>,
    open_pos: Vec<u32>,
}

#[class]
impl Timeline {
    /// Builds the probe's data: the 5,000 fake issues of `proji-fixture`, 5 years of dates from a
    /// fixed seed and a fixed today, and 2,000 blocker links. The work runs off the engine thread.
    pub async fn open() -> Result<Timeline, String> {
        blocking(build).await.map_err(|error| error.to_string())
    }

    /// The IDs of the issues that have children: the rows that start open.
    pub fn parent_ids(&self) -> Vec<String> {
        self.tree
            .children
            .iter()
            .enumerate()
            .filter(|(_, children)| !children.is_empty())
            .map(|(index, _)| self.issues[index].id.clone())
            .collect()
    }

    /// Makes `open` the open rows and returns the rows to show. The flattening is made once for an
    /// open state; calling this again with the same set returns the same rows without walking the
    /// tree. The frame queries use the rows this last call returned.
    pub fn rows(&mut self, open: Vec<String>) -> Vec<Row> {
        let mut set = HashSet::with_capacity(open.len());
        for id in open {
            if let Some(index) = self.by_id.get(&id) {
                set.insert(*index);
            }
        }
        let key = Tree::signature(&set);
        if key != self.open_key {
            let rows = self.tree.flatten(&set);
            self.open_pos = vec![u32::MAX; self.issues.len()];
            for (position, index) in rows.iter().enumerate() {
                self.open_pos[*index] = position as u32;
            }
            self.open_rows = rows;
            self.open_key = key;
        }
        let today = self.today;
        self.open_rows
            .iter()
            .map(|index| {
                rows::row(
                    &self.issues[*index],
                    &self.displays[*index],
                    today,
                    self.tree.has_children(*index),
                )
            })
            .collect()
    }

    /// One frame of the timeline: only the rows near the viewport, the date cells near it, and the
    /// blocker lines of those rows. `first_row` and `row_count` come from the list's scroll
    /// position; `offset` and `width` are the date lane's.
    pub fn frame(&self, query: FrameQuery) -> Frame {
        let view = draw::View {
            zoom: Zoom::parse(&query.zoom).unwrap_or(Zoom::Month),
            first_row: query.first_row as usize,
            row_count: query.row_count as usize,
            offset: query.offset,
            width: query.width,
            show_all_blockers: query.show_all_blockers,
            selected: query
                .selected
                .as_deref()
                .and_then(|id| self.by_id.get(id).copied()),
            today: self.today,
            first_day: self.first_day,
            days: self.days,
            displays: &self.displays,
            issues: &self.issues,
            links: &self.links,
            open_rows: &self.open_rows,
            open_pos: &self.open_pos,
        };
        draw::frame(&view)
    }

    /// The zoom one step in or out, and the offset that keeps the selected issue's first date at
    /// its screen x when that date is on screen, else the center date where it was.
    pub fn zoom(
        &self,
        zoom: String,
        inward: bool,
        offset: f32,
        width: f32,
        selected: Option<String>,
    ) -> ZoomResult {
        let current = Zoom::parse(&zoom).unwrap_or(Zoom::Month);
        let anchor = selected
            .as_deref()
            .and_then(|id| self.by_id.get(id).copied())
            .and_then(|index| self.displays[index].begin());
        zoom_to(
            current,
            inward,
            offset,
            width,
            anchor,
            self.first_day,
            self.days,
        )
    }

    /// The offset after scrolling by `dx` points (negative: earlier), kept inside the range.
    pub fn scroll_by(&self, zoom: String, offset: f32, width: f32, dx: f32) -> f32 {
        let ppd = Zoom::parse(&zoom).unwrap_or(Zoom::Month).points_per_day();
        clamp_offset(offset + dx, self.days, ppd, width)
    }

    /// The offset that puts today in the middle of the viewport, kept inside the range.
    pub fn today_offset(&self, zoom: String, width: f32) -> f32 {
        let ppd = Zoom::parse(&zoom).unwrap_or(Zoom::Month).points_per_day();
        let x = (self.today.days() - self.first_day.days()) as f32 * ppd + ppd * 0.5;
        clamp_offset(x - width / 2.0, self.days, ppd, width)
    }
}

/// Builds the probe's data. It makes no request and reads no file.
pub(crate) fn build() -> Timeline {
    let issues = proji_fixture::generate(SEED);
    let tree = Tree::build(&issues);
    let today = today();
    let first_day = dates::range_start(today);
    let displays = dates::generate(&issues, &tree.children, today, SEED ^ 0xd0_7e);
    let links = links::generate(links::LINK_COUNT, issues.len(), SEED ^ 0x11_0c);
    let by_id = issues
        .iter()
        .enumerate()
        .map(|(index, issue)| (issue.id.clone(), index))
        .collect();
    Timeline {
        issues,
        displays,
        tree,
        links,
        by_id,
        today,
        first_day,
        days: dates::RANGE_DAYS,
        open_key: u64::MAX,
        open_rows: Vec::new(),
        open_pos: Vec::new(),
    }
}

/// Zooms with the anchor day kept where it is on screen. The anchor is the selected issue's first
/// date when that date is on screen; otherwise the day at the center of the viewport stays there.
pub(crate) fn zoom_to(
    current: Zoom,
    inward: bool,
    offset: f32,
    width: f32,
    anchor: Option<Day>,
    first_day: Day,
    days: i32,
) -> ZoomResult {
    let next = if inward {
        current.inward()
    } else {
        current.outward()
    };
    let old = current.points_per_day();
    let new = next.points_per_day();
    if next == current {
        return ZoomResult {
            zoom: current.name().to_owned(),
            offset: clamp_offset(offset, days, new, width),
        };
    }
    let screen_x = |day: Day| (day.days() - first_day.days()) as f32 * old - offset;
    let new_offset = match anchor {
        Some(day) if screen_x(day) >= -0.5 && screen_x(day) <= width + 0.5 => {
            (day.days() - first_day.days()) as f32 * new - screen_x(day)
        }
        _ => (offset + width / 2.0) / old * new - width / 2.0,
    };
    ZoomResult {
        zoom: next.name().to_owned(),
        offset: clamp_offset(new_offset, days, new, width),
    }
}

/// Keeps an offset inside the content: from 0 to the last point where the lane still covers it.
fn clamp_offset(offset: f32, days: i32, points_per_day: f32, width: f32) -> f32 {
    let content = days as f32 * points_per_day;
    offset.clamp(0.0, (content - width).max(0.0))
}

#[cfg(test)]
impl Timeline {
    /// The probe data's displays, for the Rust tests only.
    pub(crate) fn displays_for_test(&self) -> &[Display] {
        &self.displays
    }

    /// The probe data's blocker links, for the Rust tests only.
    pub(crate) fn links_for_test(&self) -> &Links {
        &self.links
    }
}
