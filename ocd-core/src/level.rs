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
use crate::prefab::{self, Marker, Prefab};
use crate::rng::Rng;
use crate::state::{Entity, Kind, State, Tile, MAX_AP, PLAYER, SIGHT};

pub const MAP_W: i32 = 33;
pub const MAP_H: i32 = 25;

const ROOMS: usize = 6;
const ROOM_MIN: i32 = 5;
const ROOM_MAX: i32 = 8;
/// The boss room is authored, not carved. Edit `prefabs/chandelier.map` (or
/// open it in `tools/editor.html`) and the change ships without touching Rust.
const ARENA_SRC: &str = include_str!("../prefabs/chandelier.map");

/// Parsed once per run. A malformed prefab is a build-time authoring mistake,
/// so failing loudly beats generating a silently broken dungeon.
fn arena_prefab() -> Prefab {
    prefab::parse(ARENA_SRC).unwrap_or_else(|e| panic!("prefabs/chandelier.map: {e}"))
}

/// Builds a run from a hand-drawn dungeon instead of generating one.
///
/// The map is the author's; the seed still drives everything else — critical
/// rolls, spawns, the warden's choices — so `(map, seed, actions)` replays a
/// community run exactly the way `(seed, actions)` replays a generated one.
pub fn new_game_from(seed: u64, plan: &Prefab) -> Result<State, Vec<prefab::Issue>> {
    let issues = prefab::validate(plan);
    if !issues.is_empty() {
        return Err(issues);
    }
    let dims = Dims::new(plan.w, plan.h);
    let (ax, ay, aw, ah) = prefab::arena_box(plan).expect("validated dungeons have an arena");

    let mut state = State {
        seed,
        rng: Rng::from_seed(seed),
        dims,
        turn: 1,
        phase: Phase::Player,
        ap: MAX_AP,
        ember: 2,
        cooldowns: [0; 3],
        tiles: plan.tiles.clone(),
        visible: vec![false; dims.len()],
        entities: Vec::new(),
        next_id: PLAYER,
        arena: Rect::new(ax, ay, aw, ah),
        arena_entered: None,
        victory: None,
    };

    let start = plan
        .markers_of(Marker::PlayerStart)
        .next()
        .expect("validated dungeons have a start");
    state
        .entities
        .push(Entity::new(PLAYER, Kind::Player, start));
    state.next_id = PLAYER + 1;

    for w in plan.markers_of(Marker::Warden) {
        let p = free_near(&state, w);
        push_entity(&mut state, Kind::Warden, p);
    }
    for w in plan.markers_of(Marker::Wretch) {
        let p = free_near(&state, w);
        push_entity(&mut state, Kind::Wretch, p);
    }

    state.visible = fov::compute(&state, start, SIGHT);
    Ok(state)
}

pub fn new_game(seed: u64) -> State {
    let dims = Dims::new(MAP_W, MAP_H);
    let mut rng = Rng::from_seed(seed);
    let mut tiles = vec![Tile::Wall; dims.len()];
    let plan = arena_prefab();
    let (arena_w, arena_h) = (plan.w, plan.h);

    // --- rooms -------------------------------------------------------------
    let mut rooms: Vec<Rect> = Vec::new();

    // The arena is placed first, hard against one edge, so it is always far
    // from wherever the player starts.
    let arena_y = 1 + rng.below((dims.h - arena_h - 2).max(1) as u32) as i32;
    let arena = Rect::new(dims.w - arena_w - 1, arena_y, arena_w, arena_h);
    rooms.push(arena);

    let mut tries = 0;
    while rooms.len() < ROOMS && tries < 400 {
        tries += 1;
        let w = ROOM_MIN + rng.below((ROOM_MAX - ROOM_MIN + 1) as u32) as i32;
        let h = ROOM_MIN + rng.below((ROOM_MAX - ROOM_MIN + 1) as u32) as i32;
        // Rooms stay out of the arena's column so the approach is a corridor.
        let x = 1 + rng.below((dims.w - arena_w - w - 3).max(1) as u32) as i32;
        let y = 1 + rng.below((dims.h - h - 2).max(1) as u32) as i32;
        let r = Rect::new(x, y, w, h);
        if rooms.iter().any(|o| r.touches(o, 2)) {
            continue;
        }
        rooms.push(r);
    }

    for r in rooms.iter().skip(1) {
        for p in r.iter() {
            tiles[dims.index(p)] = Tile::Floor;
        }
    }
    // The arena is stamped from the prefab rather than carved, so its walls,
    // braziers and pillars are exactly what was drawn.
    for p in plan_iter(&plan) {
        tiles[dims.index(Pos::new(arena.x + p.x, arena.y + p.y))] = plan.tile(p);
    }

    // --- corridors ---------------------------------------------------------
    // Each room is joined to the one before it. Connectivity is therefore a
    // property of the construction, not something to verify afterwards.
    for i in 1..rooms.len() {
        let a = rooms[i].center();
        // Joining to the arena aims at one of its doors; joining to an ordinary
        // room aims at the middle. Without that, a corridor would breach the
        // prefab's wall wherever it happened to arrive.
        let b = if i == 1 {
            let doors: Vec<Pos> = plan
                .doors()
                .map(|d| Pos::new(arena.x + d.x, arena.y + d.y))
                .collect();
            let pick = doors[rng.below(doors.len().max(1) as u32) as usize % doors.len()];
            // Step one tile outside the door so the corridor meets it head on.
            let out = if pick.y == arena.y {
                Pos::new(pick.x, pick.y - 1)
            } else if pick.y == arena.y + arena.h - 1 {
                Pos::new(pick.x, pick.y + 1)
            } else if pick.x == arena.x {
                Pos::new(pick.x - 1, pick.y)
            } else {
                Pos::new(pick.x + arena.w, pick.y)
            };
            tiles[dims.index(pick)] = Tile::Floor;
            out
        } else {
            rooms[i - 1].center()
        };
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

    state
        .entities
        .push(Entity::new(PLAYER, Kind::Player, start));
    state.next_id = PLAYER + 1;

    let at = |p: Pos| Pos::new(arena.x + p.x, arena.y + p.y);
    let warden_pos = plan
        .markers_of(Marker::Warden)
        .next()
        .map(at)
        .unwrap_or_else(|| arena.center());
    let warden_pos = free_near(&state, warden_pos);
    push_entity(&mut state, Kind::Warden, warden_pos);

    // One sleeper per room along the way, plus a guard inside the arena.
    for r in rooms.iter().skip(1) {
        if r.center() == start_room.center() {
            continue;
        }
        let p = free_near(&state, r.center());
        push_entity(&mut state, Kind::Wretch, p);
    }
    let guards: Vec<Pos> = plan.markers_of(Marker::Wretch).map(at).collect();
    for g in guards {
        let g = free_near(&state, g);
        push_entity(&mut state, Kind::Wretch, g);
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

/// Every position inside a prefab, in reading order.
fn plan_iter(p: &Prefab) -> impl Iterator<Item = Pos> + '_ {
    (0..p.h).flat_map(move |y| (0..p.w).map(move |x| Pos::new(x, y)))
}
