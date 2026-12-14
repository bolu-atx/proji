//! The geometry of the relation map (stories 10.1 and 10.3): the camera that maps world positions to
//! points on the canvas, the level of detail at a zoom, the titles cut to fit a card, the curves of
//! the edges and the hit tests. Pure, so TSX draws and Rust hit-tests with one mapping.
//!
//! A canvas point is `(world - camera) * zoom * UNIT + size / 2`. TSX draws with exactly that. World
//! units are points at zoom 1.

#[cfg(test)]
#[path = "camera_tests.rs"]
mod tests;

/// Points per world unit at zoom 1.
pub const UNIT: f64 = 1.0;
/// The least zoom.
pub const MIN_ZOOM: f64 = 0.1;
/// The most zoom.
pub const MAX_ZOOM: f64 = 4.0;
/// The most zoom a fit gives: a small map is not blown up.
const FIT_MAX: f64 = 1.0;
/// Room kept free around a fit, in points.
const FIT_PAD: f64 = 24.0;
/// The width of a lane header at the left edge of the canvas, in points.
pub const LANE_HEADER: f64 = 200.0;
/// The height of the column headers at the top of the canvas, in points.
pub const COLUMN_HEADER: f64 = 32.0;
/// The average width of one character of a 12 pt Inter title, in points.
const CHAR_W: f64 = 6.4;
/// The width of one character of the 11 pt mono key.
const KEY_W: f64 = 6.7;
/// The room a card's line keeps for its padding, state dot and initials, in points.
const LINE_ROOM: f64 = 34.0;
/// How near a press must be to an edge, in points.
const EDGE_HIT: f64 = 5.0;
/// How many straight pieces a curve is cut into for a hit test.
const CURVE_STEPS: usize = 24;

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

/// How much of a card shows at a zoom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    /// The key, the title and the rest of the card.
    Title,
    /// The key only.
    Key,
    /// A plain block only.
    Dot,
}

/// A rectangle in world units, by its edges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    /// The left edge.
    pub x0: f64,
    /// The top edge.
    pub y0: f64,
    /// The right edge.
    pub x1: f64,
    /// The bottom edge.
    pub y1: f64,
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

    /// A camera that shows `bounds` in a canvas of `width` by `height`, below the column headers
    /// (`top` points) and right of the lane headers (`left` points). No bounds: the default camera.
    pub fn fit(bounds: Option<Bounds>, width: f64, height: f64, left: f64, top: f64) -> Camera {
        let Some(b) = bounds else {
            return Camera::default();
        };
        let room_x = (width - left - 2.0 * FIT_PAD).max(40.0);
        let room_y = (height - top - 2.0 * FIT_PAD).max(40.0);
        let zoom_x = room_x / ((b.x1 - b.x0).max(1e-6) * UNIT);
        let zoom_y = room_y / ((b.y1 - b.y0).max(1e-6) * UNIT);
        let zoom = zoom_x.min(zoom_y).clamp(MIN_ZOOM, FIT_MAX);
        let scale = zoom * UNIT;
        // The middle of the free room, on the canvas.
        let (mx, my) = (left + FIT_PAD + room_x / 2.0, top + FIT_PAD + room_y / 2.0);
        // The bounds start at the top left of the room when they are smaller than it.
        let cx = if (b.x1 - b.x0) * scale < room_x {
            b.x0 + (room_x / 2.0) / scale
        } else {
            (b.x0 + b.x1) / 2.0
        };
        let cy = if (b.y1 - b.y0) * scale < room_y {
            b.y0 + (room_y / 2.0) / scale
        } else {
            (b.y0 + b.y1) / 2.0
        };
        Camera {
            x: cx - (mx - width / 2.0) / scale,
            y: cy - (my - height / 2.0) / scale,
            zoom,
        }
    }

    /// How much of a card shows: the whole card while it is big enough to read, then the key, then
    /// a plain block.
    pub fn detail(&self) -> Detail {
        if self.zoom >= 0.75 {
            Detail::Title
        } else if self.zoom >= 0.4 {
            Detail::Key
        } else {
            Detail::Dot
        }
    }
}

/// Cuts `text` to at most `most` characters, with `…` at the end when it is cut.
pub fn cut(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let mut s: String = text.chars().take(most.saturating_sub(1)).collect();
    s.push('…');
    s
}

/// The title of a card of `width` world units at a zoom, cut to fit. A card has the key on its own
/// line; a subtask's card has one line, with the key before the title. Empty below `Title`.
pub fn card_title(key: &str, title: &str, width: f64, sub: bool, camera: &Camera) -> String {
    if camera.detail() != Detail::Title || width <= 0.0 {
        return String::new();
    }
    let mut room = width * camera.scale() - LINE_ROOM;
    if sub {
        room -= key.chars().count() as f64 * KEY_W + 24.0;
    }
    let most = (room / CHAR_W).floor().max(0.0) as usize;
    if most < 4 {
        return String::new();
    }
    cut(title, most)
}

/// The curve of an edge between two cards (centres and sizes in world units): start, two control
/// points, end. Left to right it runs from the right side of the first card to the left side of the
/// second. In one column it leaves and enters on the right. Right to left it mirrors.
pub fn curve(from: (f64, f64, f64), to: (f64, f64, f64)) -> [f64; 8] {
    let ((fx, fy, fw), (tx, ty, tw)) = (from, to);
    if (tx - fx).abs() < 1.0 {
        let (sx, ex) = (fx + fw / 2.0, tx + tw / 2.0);
        let k = 36.0 + (ty - fy).abs() * 0.15;
        return [sx, fy, sx + k, fy, ex + k, ty, ex, ty];
    }
    let (sx, ex, sign) = if tx > fx {
        (fx + fw / 2.0, tx - tw / 2.0, 1.0)
    } else {
        (fx - fw / 2.0, tx + tw / 2.0, -1.0)
    };
    let k = ((ex - sx).abs() / 2.0).max(40.0) * sign;
    [sx, fy, sx + k, fy, ex - k, ty, ex, ty]
}

/// The point at `t` (0 to 1) of a curve.
fn curve_at(c: &[f64], t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    let (a, b, d, e) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    (
        a * c[0] + b * c[2] + d * c[4] + e * c[6],
        a * c[1] + b * c[3] + d * c[5] + e * c[7],
    )
}

/// True if canvas point `p` is near a curve (world units, see `curve`) drawn with this camera.
pub fn on_curve(p: (f64, f64), path: &[f64], camera: &Camera, width: f64, height: f64) -> bool {
    if path.len() != 8 {
        return false;
    }
    let point = |t: f64| {
        let (x, y) = curve_at(path, t);
        camera.point(x, y, width, height)
    };
    (0..CURVE_STEPS).any(|i| {
        let a = point(i as f64 / CURVE_STEPS as f64);
        let b = point((i + 1) as f64 / CURVE_STEPS as f64);
        segment_distance(p, a, b) <= EDGE_HIT
    })
}

/// True if canvas point `(px, py)` is on a card drawn at `(cx, cy)` with this size in points.
pub fn on_card(px: f64, py: f64, cx: f64, cy: f64, w: f64, h: f64) -> bool {
    w > 0.0 && (px - cx).abs() <= w / 2.0 && (py - cy).abs() <= h / 2.0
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
