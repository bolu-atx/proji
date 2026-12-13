//! The geometry of the relation map (story 10.1): the camera that maps world positions to points on
//! the canvas, the level of detail of the labels at a zoom, the size of each node's box, and the hit
//! tests. Pure, so TSX draws and Rust hit-tests with one mapping. Ported from ghit's `core/map.rs`,
//! without its terminal cells and glyphs.
//!
//! A canvas point is `(world - camera) * zoom * UNIT + size / 2`. TSX draws with exactly that.

#[cfg(test)]
#[path = "camera_tests.rs"]
mod tests;

/// Points per world unit at zoom 1. The spring length (6 units) is then 132 points.
pub const UNIT: f64 = 22.0;
/// The least zoom.
pub const MIN_ZOOM: f64 = 0.1;
/// The most zoom.
pub const MAX_ZOOM: f64 = 4.0;
/// The most zoom a fit gives: a small map is not blown up.
const FIT_MAX: f64 = 1.5;
/// Room kept free around a fit, in points, for the labels at the sides.
const FIT_ROOM_X: f64 = 160.0;
const FIT_ROOM_Y: f64 = 60.0;
/// The height of a node's box, in points.
pub const BOX_H: f64 = 24.0;
/// The radius of a node drawn as a dot.
pub const DOT_R: f64 = 6.0;
/// The average width of one character of the label font, in points (13 pt Inter).
const CHAR_W: f64 = 7.0;
/// The padding inside a box, left and right together.
const BOX_PAD: f64 = 20.0;
/// How near a press must be to an edge, in points.
const EDGE_HIT: f64 = 5.0;

/// The view onto the world: the world point at the centre of the canvas, and the zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// The world point at the centre.
    pub x: f64,
    /// The world point at the centre.
    pub y: f64,
    /// The zoom: 1 is `UNIT` points per world unit.
    pub zoom: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        }
    }
}

/// How much of a label shows at a zoom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    /// The key and the title, cut at this many characters.
    Title(usize),
    /// The key only.
    Key,
    /// A dot only.
    Dot,
}

impl Camera {
    /// A camera at a place and zoom, with the zoom kept in its limits (a bad number is 1).
    pub fn new(x: f64, y: f64, zoom: f64) -> Camera {
        let finite = |v: f64, or: f64| if v.is_finite() { v } else { or };
        Camera {
            x: finite(x, 0.0),
            y: finite(y, 0.0),
            zoom: finite(zoom, 1.0).clamp(MIN_ZOOM, MAX_ZOOM),
        }
    }

    /// Points per world unit.
    pub fn scale(&self) -> f64 {
        self.zoom * UNIT
    }

    /// The canvas point of a world point, in a canvas of `width` by `height` points.
    pub fn point(&self, x: f64, y: f64, width: f64, height: f64) -> (f64, f64) {
        (
            (x - self.x) * self.scale() + width / 2.0,
            (y - self.y) * self.scale() + height / 2.0,
        )
    }

    /// The world point of a canvas point.
    pub fn world(&self, px: f64, py: f64, width: f64, height: f64) -> (f64, f64) {
        (
            (px - width / 2.0) / self.scale() + self.x,
            (py - height / 2.0) / self.scale() + self.y,
        )
    }

    /// Zooms by `factor`, keeping the world point under canvas point `(px, py)` where it is.
    pub fn zoom_at(&self, factor: f64, px: f64, py: f64, width: f64, height: f64) -> Camera {
        let factor = if factor.is_finite() && factor > 0.0 {
            factor
        } else {
            1.0
        };
        let (wx, wy) = self.world(px, py, width, height);
        let zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let scale = zoom * UNIT;
        Camera {
            x: wx - (px - width / 2.0) / scale,
            y: wy - (py - height / 2.0) / scale,
            zoom,
        }
    }

    /// A camera that shows every point in a canvas of `width` by `height`, with room for the labels.
    /// No point: the default camera.
    pub fn fit(points: &[(f64, f64)], width: f64, height: f64) -> Camera {
        if points.is_empty() {
            return Camera::default();
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for &(x, y) in points {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        let room_x = (width - 2.0 * FIT_ROOM_X).max(40.0);
        let room_y = (height - 2.0 * FIT_ROOM_Y).max(40.0);
        let zoom_x = room_x / ((x1 - x0).max(1e-6) * UNIT);
        let zoom_y = room_y / ((y1 - y0).max(1e-6) * UNIT);
        Camera {
            x: (x0 + x1) / 2.0,
            y: (y0 + y1) / 2.0,
            zoom: zoom_x.min(zoom_y).clamp(MIN_ZOOM, FIT_MAX),
        }
    }

    /// How much of a label shows: titles while nodes sit far apart, then keys, then dots.
    pub fn detail(&self) -> Detail {
        if self.zoom >= 0.8 {
            Detail::Title(((self.zoom * 18.0) as usize).clamp(8, 24))
        } else if self.zoom >= 0.35 {
            Detail::Key
        } else {
            Detail::Dot
        }
    }
}

/// A label for one node at a detail: `APP-16 Fix the login`, cut with `…`.
pub fn label(key: &str, title: &str, detail: Detail) -> String {
    match detail {
        Detail::Dot => String::new(),
        Detail::Key => key.to_owned(),
        Detail::Title(most) => {
            let count = title.chars().count();
            let cut: String = if count > most {
                let mut s: String = title.chars().take(most.saturating_sub(1)).collect();
                s.push('…');
                s
            } else {
                title.to_owned()
            };
            if cut.is_empty() {
                key.to_owned()
            } else {
                format!("{key} {cut}")
            }
        }
    }
}

/// The width of a node's box for a label, in points. A dot has none.
pub fn box_width(label: &str) -> f64 {
    if label.is_empty() {
        0.0
    } else {
        label.chars().count() as f64 * CHAR_W + BOX_PAD
    }
}

/// True if canvas point `(px, py)` is on a node drawn at `(cx, cy)` with a box of `width` (0 is a dot).
pub fn on_node(px: f64, py: f64, cx: f64, cy: f64, width: f64) -> bool {
    if width <= 0.0 {
        return (px - cx).hypot(py - cy) <= DOT_R + 2.0;
    }
    (px - cx).abs() <= width / 2.0 && (py - cy).abs() <= BOX_H / 2.0
}

/// The distance from canvas point `p` to the segment from `a` to `b`.
pub fn segment_distance(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length2 = dx * dx + dy * dy;
    let t = if length2 <= 1e-12 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length2).clamp(0.0, 1.0)
    };
    (p.0 - (a.0 + t * dx)).hypot(p.1 - (a.1 + t * dy))
}

/// True if canvas point `p` is on the segment from `a` to `b`.
pub fn on_edge(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> bool {
    segment_distance(p, a, b) <= EDGE_HIT
}
