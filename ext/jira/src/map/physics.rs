//! The force layout of the relation map (story 10.1). Pure: nodes are indexes, edges carry a style,
//! and `step()` moves the simulation. Ported from ghit's `model/physics.rs` (its tests too), without
//! its milestone hubs. The values that the layout dialog tunes (story 10.2) are in `tuning.rs`.
//!
//! It runs in Rust, in `blocking`, until it settles or reaches a step limit (`settle`). Only the final
//! positions cross to TSX: there is no animation. It is deterministic: start positions come from a
//! fixed seed and each issue's ID, and every step is plain arithmetic in a fixed order.

use std::collections::{HashMap, HashSet};

#[cfg(test)]
#[path = "physics_tests.rs"]
mod tests;

/// The seed of the start positions. ghit's map uses the same one.
pub const SEED: u64 = 270;
/// The most steps one settle runs. A layout that has not settled by then is shown as it is.
pub const MAX_STEPS: usize = 1500;
/// Kinetic energy per node under which the layout counts as settled.
const SETTLED_ENERGY_PER_NODE: f64 = 1e-3;
/// Integration time step.
const DT: f64 = 1.0;
/// Squared distance under which two nodes count as coincident.
const COINCIDENT: f64 = 1e-12;

/// How an edge pulls its two ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeStyle {
    /// A plain spring (a parent link).
    Link,
    /// `a` blocks `b`: a spring plus the growth force that pushes `b` ahead of `a`.
    Directed,
    /// Another link: a plain spring.
    Relates,
}

/// The axis along which blockers sit before what they block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Growth {
    /// No pull.
    Off,
    /// Blocked issues to the left.
    Left,
    /// Blocked issues above.
    Up,
    /// Blocked issues to the right.
    #[default]
    Right,
    /// Blocked issues below.
    Down,
}

impl Growth {
    /// The unit vector of the growth axis (y grows downward).
    fn unit(self) -> (f64, f64) {
        match self {
            Growth::Off => (0.0, 0.0),
            Growth::Left => (-1.0, 0.0),
            Growth::Up => (0.0, -1.0),
            Growth::Right => (1.0, 0.0),
            Growth::Down => (0.0, 1.0),
        }
    }
}

/// The values of the simulation. The layout dialog (story 10.2, `tuning.rs`) changes seven of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Physics {
    /// Pair repulsion: the force is `repulsion * r / (r^2 + soft^2)^1.5`.
    pub repulsion: f64,
    /// The softening distance that keeps close pairs from exploding.
    pub softening: f64,
    /// The spring rest length.
    pub spring_length: f64,
    /// The spring constant.
    pub spring_strength: f64,
    /// The pull toward the origin, per unit of distance.
    pub gravity: f64,
    /// The axis that blocker links grow along.
    pub growth: Growth,
    /// The constant force that pushes a blocked node ahead of its blocker.
    pub growth_strength: f64,
    /// The velocity kept after each step (1.0 is no damping).
    pub damping: f64,
    /// The speed limit per step.
    pub max_speed: f64,
}

impl Default for Physics {
    fn default() -> Self {
        Physics {
            repulsion: 60.0,
            softening: 1.0,
            spring_length: 6.0,
            spring_strength: 0.08,
            gravity: 0.03,
            growth: Growth::Right,
            growth_strength: 0.3,
            damping: 0.6,
            max_speed: 3.0,
        }
    }
}

/// One simulated node.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    /// A stable ID (from the issue ID): it survives a rebuild.
    pub id: u64,
    /// The position.
    pub x: f64,
    /// The position.
    pub y: f64,
    /// The velocity.
    pub vx: f64,
    /// The velocity.
    pub vy: f64,
    /// A pinned node pushes and pulls, but never moves.
    pub pinned: bool,
}

/// The simulation: bodies, edges and the values.
#[derive(Clone, Debug)]
pub struct Layout {
    /// The values.
    pub physics: Physics,
    /// The values changed since the last settle: the next build settles every node that is not
    /// pinned, not only the new ones (story 10.2).
    pub settle_all: bool,
    seed: u64,
    bodies: Vec<Body>,
    edges: Vec<(usize, usize, EdgeStyle)>,
}

impl Layout {
    /// An empty layout.
    pub fn new(seed: u64, physics: Physics) -> Self {
        Layout {
            physics,
            settle_all: false,
            seed,
            bodies: Vec::new(),
            edges: Vec::new(),
        }
    }

    /// The bodies, in the order of the last rebuild.
    pub fn bodies(&self) -> &[Body] {
        &self.bodies
    }

    /// Replaces the nodes and edges. A node whose ID stays keeps its position, velocity and pin; a new
    /// one starts at a seeded place from its ID alone. Edges index into `ids`; others drop.
    pub fn rebuild(&mut self, ids: &[u64], edges: &[(usize, usize, EdgeStyle)]) {
        let radius = self.physics.spring_length * (1.0 + (ids.len() as f64).sqrt());
        let old: HashMap<u64, Body> = self.bodies.drain(..).map(|b| (b.id, b)).collect();
        self.bodies = ids
            .iter()
            .map(|&id| {
                old.get(&id).cloned().unwrap_or_else(|| {
                    let (x, y) = seeded_point(self.seed, id, radius);
                    Body {
                        id,
                        x,
                        y,
                        vx: 0.0,
                        vy: 0.0,
                        pinned: false,
                    }
                })
            })
            .collect();
        let n = ids.len();
        self.edges = edges
            .iter()
            .copied()
            .filter(|&(a, b, _)| a < n && b < n && a != b)
            .collect();
    }

    /// Moves body `i` and stops it.
    pub fn set_position(&mut self, i: usize, x: f64, y: f64) {
        if let Some(b) = self.bodies.get_mut(i) {
            b.x = x;
            b.y = y;
            b.vx = 0.0;
            b.vy = 0.0;
        }
    }

    /// Pins body `i` where it is.
    pub fn pin(&mut self, i: usize) {
        if let Some(b) = self.bodies.get_mut(i) {
            b.pinned = true;
            b.vx = 0.0;
            b.vy = 0.0;
        }
    }

    /// Lets body `i` move again.
    pub fn unpin(&mut self, i: usize) {
        if let Some(b) = self.bodies.get_mut(i) {
            b.pinned = false;
        }
    }

    /// The total kinetic energy (unit mass).
    pub fn kinetic_energy(&self) -> f64 {
        self.bodies
            .iter()
            .map(|b| 0.5 * (b.vx * b.vx + b.vy * b.vy))
            .sum()
    }

    /// True when the motion is too small to matter. The limit counts only the bodies that can move:
    /// many held or pinned bodies must not let a few free ones stop early.
    pub fn settled(&self) -> bool {
        let free = self.bodies.iter().filter(|b| !b.pinned).count();
        free == 0 || self.kinetic_energy() < SETTLED_ENERGY_PER_NODE * free as f64
    }

    /// Runs until the layout settles, or `max_steps`. The bodies whose IDs are in `hold` do not move
    /// while it runs (as if pinned); their own pins stay as they were. Gives the number of steps.
    pub fn settle(&mut self, hold: &HashSet<u64>, max_steps: usize) -> usize {
        let was: Vec<bool> = self.bodies.iter().map(|b| b.pinned).collect();
        for b in &mut self.bodies {
            if hold.contains(&b.id) {
                b.pinned = true;
            }
        }
        let mut steps = 0;
        // A fresh layout is at rest: the first step sets it moving.
        while steps < max_steps && (steps == 0 || !self.settled()) {
            self.step();
            steps += 1;
        }
        for (b, pinned) in self.bodies.iter_mut().zip(was) {
            b.pinned = pinned;
            b.vx = 0.0;
            b.vy = 0.0;
        }
        steps
    }

    /// One step: add up the forces, then semi-implicit Euler with damping and a speed limit. Pinned
    /// nodes push and pull but never move.
    pub fn step(&mut self) {
        let p = &self.physics;
        let n = self.bodies.len();
        let mut f = vec![(0.0f64, 0.0f64); n];

        for i in 0..n {
            for j in (i + 1)..n {
                let (mut dx, mut dy) = (
                    self.bodies[i].x - self.bodies[j].x,
                    self.bodies[i].y - self.bodies[j].y,
                );
                let mut r2 = dx * dx + dy * dy;
                if r2 < COINCIDENT {
                    // Coincident: push apart along a fixed direction that depends on the pair.
                    let a = (i * 31 + j) as f64;
                    (dx, dy) = (a.cos() * 1e-3, a.sin() * 1e-3);
                    r2 = dx * dx + dy * dy;
                }
                let k = p.repulsion / (r2 + p.softening * p.softening).powf(1.5);
                f[i].0 += k * dx;
                f[i].1 += k * dy;
                f[j].0 -= k * dx;
                f[j].1 -= k * dy;
            }
        }

        let (ux, uy) = p.growth.unit();
        for &(a, b, style) in &self.edges {
            let (dx, dy) = (
                self.bodies[b].x - self.bodies[a].x,
                self.bodies[b].y - self.bodies[a].y,
            );
            let r = (dx * dx + dy * dy).sqrt();
            if r > 1e-9 {
                let k = p.spring_strength * (r - p.spring_length) / r;
                f[a].0 += k * dx;
                f[a].1 += k * dy;
                f[b].0 -= k * dx;
                f[b].1 -= k * dy;
            }
            if style == EdgeStyle::Directed {
                f[b].0 += p.growth_strength * ux;
                f[b].1 += p.growth_strength * uy;
                f[a].0 -= p.growth_strength * ux;
                f[a].1 -= p.growth_strength * uy;
            }
        }

        for (b, (fx, fy)) in self.bodies.iter_mut().zip(f) {
            if b.pinned {
                b.vx = 0.0;
                b.vy = 0.0;
                continue;
            }
            let (fx, fy) = (fx - p.gravity * b.x, fy - p.gravity * b.y);
            b.vx = (b.vx + fx * DT) * p.damping;
            b.vy = (b.vy + fy * DT) * p.damping;
            let speed = (b.vx * b.vx + b.vy * b.vy).sqrt();
            if speed > p.max_speed {
                b.vx *= p.max_speed / speed;
                b.vy *= p.max_speed / speed;
            }
            b.x += b.vx * DT;
            b.y += b.vy * DT;
        }
    }
}

/// A stable body ID for an issue ID: its number, or an FNV-1a hash of the text if it is not one.
pub fn body_id(issue_id: &str) -> u64 {
    issue_id.parse::<u64>().unwrap_or_else(|_| {
        issue_id.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        })
    })
}

/// splitmix64: a tiny seeded generator, enough for start positions.
fn splitmix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A point in a disc of `radius`: a pure function of the seed and the ID.
fn seeded_point(seed: u64, id: u64, radius: f64) -> (f64, f64) {
    let h1 = splitmix(seed ^ splitmix(id));
    let h2 = splitmix(h1);
    let unit = |h: u64| (h >> 11) as f64 / (1u64 << 53) as f64;
    let (angle, r) = (unit(h1) * std::f64::consts::TAU, radius * unit(h2).sqrt());
    (r * angle.cos(), r * angle.sin())
}
