//! Dungeon generation.
//!
//! The whole map is derived from the seed, so a run is still exactly
//! `(seed, Vec<Action>)`: the server replays it without ever storing a map.
//!
//! Rooms are placed by rejection sampling and each new room is joined to the
//! previous one, which makes the dungeon connected *by construction* rather
//! than by a check afterwards. That matters — an earlier hand-drawn layout with
//! a diagonal wall split the map in two and made the boss unreachable, which
//! only showed up as a mysterious 0% win rate.

use crate::event::Phase;
use crate::fov;
use crate::geom::{Dims, Pos, Rect};
use crate::rng::Rng;
use crate::state::{Entity, Kind, State, Tile, MAX_AP, PLAYER, SIGHT};

pub const MAP_W: i32 = 33;
pub const MAP_H: i32 = 25;

const ROOMS: usize = 6;
const ROOM_MIN: i32 = 5;
const ROOM_MAX: i32 = 8;
/// The boss room is carved larger than the rest, so arriving feels like arrival.
const ARENA_W: i32 = 11;
const ARENA_H: i32 = 9;

pub fn new_game(seed: u64) -> State {
    let dims = Dims::new(MAP_W, MAP_H);
    let mut rng = Rng::from_seed(seed);
    let mut tiles = vec![Tile::Wall; dims.len()];

    // --- rooms -------------------------------------------------------------
    let mut rooms: Vec<Rect> = Vec::new();

    // The arena is placed first, hard against one edge, so it is always far
    // from wherever the player starts.
    let arena_y = 1 + rng.below((dims.h - ARENA_H - 2).max(1) as u32) as i32;
    let arena = Rect::new(dims.w - ARENA_W - 1, arena_y, ARENA_W, ARENA_H);
    rooms.push(arena);

    let mut tries = 0;
    while rooms.len() < ROOMS && tries < 400 {
        tries += 1;
        let w = ROOM_MIN + rng.below((ROOM_MAX - ROOM_MIN + 1) as u32) as i32;
        let h = ROOM_MIN + rng.below((ROOM_MAX - ROOM_MIN + 1) as u32) as i32;
        // Rooms stay out of the arena's column so the approach is a corridor.
        let x = 1 + rng.below((dims.w - ARENA_W - w - 3).max(1) as u32) as i32;
        let y = 1 + rng.below((dims.h - h - 2).max(1) as u32) as i32;
        let r = Rect::new(x, y, w, h);
        if rooms.iter().any(|o| r.touches(o, 2)) {
            continue;
        }
        rooms.push(r);
    }

    for r in &rooms {
        for p in r.iter() {
            tiles[dims.index(p)] = Tile::Floor;
        }
    }

    // --- corridors ---------------------------------------------------------
    // Each room is joined to the one before it. Connectivity is therefore a
    // property of the construction, not something to verify afterwards.
    for i in 1..rooms.len() {
        let a = rooms[i].center();
        let b = rooms[i - 1].center();
        let horizontal_first = rng.chance(50);
        carve_l(&mut tiles, dims, a, b, horizontal_first);
    }

    // --- dressing ----------------------------------------------------------
    let mut state = State {
        seed,
        rng,
        dims,
        turn: 1,
        phase: Phase::Player,
        ap: MAX_AP,
        ember: 2,
        cooldowns: [0; 3],
        tiles,
        visible: vec![false; dims.len()],
        entities: Vec::new(),
        next_id: PLAYER,
        arena,
        arena_entered: None,
        victory: None,
    };

    // Four pillars and corner braziers in the arena: the silhouette that reads
    // best in isometric view, and the cover that keeps the flame lance fair.
    let c = arena.center();
    for (dx, dy) in [(-2, -2), (2, -2), (-2, 2), (2, 2)] {
        state.set_tile(Pos::new(c.x + dx, c.y + dy), Tile::Wall);
    }
    for (dx, dy) in [
        (-(ARENA_W / 2), -(ARENA_H / 2)),
        (ARENA_W / 2, -(ARENA_H / 2)),
        (-(ARENA_W / 2), ARENA_H / 2),
        (ARENA_W / 2, ARENA_H / 2),
    ] {
        state.set_tile(Pos::new(c.x + dx, c.y + dy), Tile::Brazier);
    }
    state.set_tile(c, Tile::Rubble);

    // One brazier per ordinary room, and a little rubble to break up the floor.
    for r in rooms.iter().skip(1) {
        state.set_tile(r.center(), Tile::Brazier);
        let n = 1 + state.rng.below(3);
        for _ in 0..n {
            let p = Pos::new(
                r.x + state.rng.below(r.w as u32) as i32,
                r.y + state.rng.below(r.h as u32) as i32,
            );
            if state.tile(p) == Tile::Floor {
                state.set_tile(p, Tile::Rubble);
            }
        }
    }

    // --- inhabitants -------------------------------------------------------
    // The player starts in the room furthest from the arena, so the dungeon is
    // always crossed rather than skipped.
    let start_room = *rooms
        .iter()
        .skip(1)
        .max_by_key(|r| r.center().manhattan(arena.center()))
        .unwrap_or(&arena);
    let start = free_near(&state, start_room.center());

    state.entities.push(Entity::new(PLAYER, Kind::Player, start));
    state.next_id = PLAYER + 1;

    let warden_pos = free_near(&state, Pos::new(c.x, c.y - 2));
    push_entity(&mut state, Kind::Warden, warden_pos);

    // One sleeper per room along the way, plus a guard inside the arena.
    for r in rooms.iter().skip(1) {
        if r.center() == start_room.center() {
            continue;
        }
        let p = free_near(&state, r.center());
        push_entity(&mut state, Kind::Wretch, p);
    }
    for (dx, dy) in [(-3, 0), (3, 1)] {
        let guard = free_near(&state, Pos::new(c.x + dx, c.y + dy));
        push_entity(&mut state, Kind::Wretch, guard);
    }

    state.visible = fov::compute(&state, start, SIGHT);
    state
}

fn push_entity(state: &mut State, kind: Kind, pos: Pos) {
    let id = state.next_id;
    state.next_id += 1;
    state.entities.push(Entity::new(id, kind, pos));
}

/// Nearest free tile to `p`, searched outward. Generation places things by
/// intent ("middle of that room"); this keeps the intent without ever dropping
/// two creatures on the same tile.
fn free_near(state: &State, p: Pos) -> Pos {
    if state.free(p) {
        return p;
    }
    for r in 1..6 {
        for dy in -r..=r {
            for dx in -r..=r {
                let q = Pos::new(p.x + dx, p.y + dy);
                if state.free(q) {
                    return q;
                }
            }
        }
    }
    p
}

fn carve_l(tiles: &mut [Tile], dims: Dims, a: Pos, b: Pos, horizontal_first: bool) {
    let corner = if horizontal_first {
        Pos::new(b.x, a.y)
    } else {
        Pos::new(a.x, b.y)
    };
    carve_line(tiles, dims, a, corner);
    carve_line(tiles, dims, corner, b);
}

fn carve_line(tiles: &mut [Tile], dims: Dims, a: Pos, b: Pos) {
    let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
    let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
    for y in y0..=y1 {
        for x in x0..=x1 {
            let p = Pos::new(x, y);
            if dims.contains(p) && tiles[dims.index(p)] == Tile::Wall {
                tiles[dims.index(p)] = Tile::Floor;
            }
        }
    }
}
