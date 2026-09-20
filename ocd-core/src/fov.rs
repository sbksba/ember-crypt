//! Field of view.
//!
//! Deliberately the simplest algorithm that is *symmetric*: a tile is lit when
//! an unobstructed line runs between it and the viewer in either direction.
//! Testing both directions matters — a single Bresenham line is not symmetric,
//! and an asymmetric field of view produces the worst bug in this genre: a
//! creature that can shoot you from a tile you cannot see it on.
//!
//! Shadowcasting would be faster and prettier. At a sight radius of 7 this
//! walks about 200 tiles per recompute, which is nothing next to one round of
//! enemy pathfinding, so clarity wins.

use crate::geom::Pos;
use crate::state::State;

/// Lit tiles around `from`, indexed like `State::tiles`.
pub fn compute(state: &State, from: Pos, radius: i32) -> Vec<bool> {
    let mut out = vec![false; state.dims.len()];
    if !state.dims.contains(from) {
        return out;
    }
    let i = state.dims.index(from);
    out[i] = true;

    for y in (from.y - radius)..=(from.y + radius) {
        for x in (from.x - radius)..=(from.x + radius) {
            let p = Pos::new(x, y);
            if !state.dims.contains(p) || from.chebyshev(p) > radius {
                continue;
            }
            if line_clear(state, from, p) || line_clear(state, p, from) {
                let i = state.dims.index(p);
                out[i] = true;
            }
        }
    }
    out
}

/// True when nothing blocks sight strictly between `a` and `b`. Both endpoints
/// are excluded, so you can always see the wall you are standing next to.
fn line_clear(state: &State, a: Pos, b: Pos) -> bool {
    let mut x = a.x;
    let mut y = a.y;
    let dx = (b.x - a.x).abs();
    let dy = -(b.y - a.y).abs();
    let sx = if a.x < b.x { 1 } else { -1 };
    let sy = if a.y < b.y { 1 } else { -1 };
    let mut err = dx + dy;

    loop {
        if x == b.x && y == b.y {
            return true;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
        if x == b.x && y == b.y {
            return true;
        }
        if state.tile(Pos::new(x, y)).blocks_sight() {
            return false;
        }
    }
}
