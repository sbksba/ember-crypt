//! Hand-authored rooms, as text.
//!
//! The arena used to be carved by Rust code in `level.rs`, which meant every
//! tweak to the boss room was a recompile and a diff nobody could picture. A
//! prefab is the same grid the ASCII debug view already prints, so what you see
//! in the editor is exactly what ships.
//!
//! ```text
//! name: chandelier
//! kind: arena
//! ---
//! ###########
//! #*.......*#
//! #....w....#
//! #..#...#..#
//! #....W....#
//! #..#.,.#..#
//! #.........#
//! #*.......*#
//! #####+#####
//! ```
//!
//! Legend: `#` wall, `.` floor, `,` rubble, `*` brazier, `@` player start,
//! `W` warden, `w` wretch, `+` a door where a corridor may attach.

use crate::geom::Pos;
use crate::state::Tile;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum Marker {
    PlayerStart,
    /// Marks a tile as part of the boss arena. The arena is the bounding box of
    /// these, which lets an author draw any shape and still get one rectangle
    /// for the clock to test against.
    Arena,
    Warden,
    Wretch,
    /// Corridors may only attach to the prefab here. Without doors the
    /// generator would punch holes through a carefully drawn wall.
    Door,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum Kind {
    /// A room the generator may stamp into a dungeon.
    Room,
    /// The boss room the generator stamps at the far end.
    Arena,
    /// A complete hand-drawn dungeon, played as-is with no generation.
    Dungeon,
}

/// Bounds on anything loaded at run time. A shared map is untrusted input, and
/// without a ceiling a pasted header could ask for a grid of millions of tiles.
pub const MAX_W: i32 = 80;
pub const MAX_H: i32 = 60;

#[derive(Clone, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Prefab {
    pub name: String,
    pub kind: Kind,
    pub w: i32,
    pub h: i32,
    pub tiles: Vec<Tile>,
    pub markers: Vec<(Marker, Pos)>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PrefabError {
    MissingSeparator,
    MissingName,
    UnknownKind(String),
    Empty,
    /// Rows of different widths. The most common authoring slip, and silent if
    /// the grid were padded instead of rejected.
    RaggedRow {
        row: usize,
        width: usize,
        expected: usize,
    },
    UnknownGlyph {
        row: usize,
        col: usize,
        glyph: char,
    },
    NoDoor,
    TooLarge {
        w: i32,
        h: i32,
    },
}

impl core::fmt::Display for PrefabError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            PrefabError::MissingSeparator => write!(f, "missing the --- separator"),
            PrefabError::MissingName => write!(f, "missing a name: line"),
            PrefabError::UnknownKind(k) => write!(f, "unknown kind: {k}"),
            PrefabError::Empty => write!(f, "the grid is empty"),
            PrefabError::RaggedRow {
                row,
                width,
                expected,
            } => {
                write!(f, "row {row} is {width} wide, expected {expected}")
            }
            PrefabError::UnknownGlyph { row, col, glyph } => {
                write!(f, "unknown glyph {glyph:?} at row {row}, column {col}")
            }
            PrefabError::NoDoor => write!(f, "no + door, so nothing can connect to it"),
            PrefabError::TooLarge { w, h } => {
                write!(f, "{w}x{h} exceeds the {MAX_W}x{MAX_H} limit")
            }
        }
    }
}

impl Prefab {
    pub fn tile(&self, p: Pos) -> Tile {
        self.tiles[(p.y * self.w + p.x) as usize]
    }

    /// Every position carrying `m`, in reading order.
    pub fn markers_of(&self, m: Marker) -> impl Iterator<Item = Pos> + '_ {
        self.markers
            .iter()
            .filter(move |(k, _)| *k == m)
            .map(|(_, p)| *p)
    }

    pub fn doors(&self) -> impl Iterator<Item = Pos> + '_ {
        self.markers_of(Marker::Door)
    }
}

pub fn parse(src: &str) -> Result<Prefab, PrefabError> {
    let (head, body) = src
        .split_once("\n---")
        .ok_or(PrefabError::MissingSeparator)?;

    let mut name = None;
    let mut kind = Kind::Room;
    for line in head.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if let Some(v) = line.strip_prefix("name:") {
            name = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("kind:") {
            kind = match v.trim() {
                "arena" => Kind::Arena,
                "room" => Kind::Room,
                "dungeon" => Kind::Dungeon,
                other => return Err(PrefabError::UnknownKind(other.to_string())),
            };
        }
    }
    let name = name.ok_or(PrefabError::MissingName)?;

    let rows: Vec<&str> = body
        .lines()
        .map(|l| l.trim_end())
        .filter(|l| !l.is_empty() && !l.starts_with("//"))
        .collect();
    if rows.is_empty() {
        return Err(PrefabError::Empty);
    }
    let w = rows[0].chars().count();
    if w == 0 {
        return Err(PrefabError::Empty);
    }

    let mut tiles = Vec::with_capacity(w * rows.len());
    let mut markers = Vec::new();
    for (y, row) in rows.iter().enumerate() {
        let chars: Vec<char> = row.chars().collect();
        if chars.len() != w {
            return Err(PrefabError::RaggedRow {
                row: y,
                width: chars.len(),
                expected: w,
            });
        }
        for (x, c) in chars.into_iter().enumerate() {
            let p = Pos::new(x as i32, y as i32);
            let tile = match c {
                '#' => Tile::Wall,
                '.' => Tile::Floor,
                ',' => Tile::Rubble,
                '*' => Tile::Brazier,
                '@' => {
                    markers.push((Marker::PlayerStart, p));
                    Tile::Floor
                }
                'W' => {
                    markers.push((Marker::Warden, p));
                    Tile::Floor
                }
                'w' => {
                    markers.push((Marker::Wretch, p));
                    Tile::Floor
                }
                '+' => {
                    markers.push((Marker::Door, p));
                    Tile::Floor
                }
                '=' => {
                    markers.push((Marker::Arena, p));
                    Tile::Floor
                }
                other => {
                    return Err(PrefabError::UnknownGlyph {
                        row: y,
                        col: x,
                        glyph: other,
                    })
                }
            };
            tiles.push(tile);
        }
    }

    if w as i32 > MAX_W || rows.len() as i32 > MAX_H {
        return Err(PrefabError::TooLarge {
            w: w as i32,
            h: rows.len() as i32,
        });
    }
    // A dungeon is complete in itself, so it needs no door; every other kind
    // exists to be joined to something.
    let kind_needs_door = !matches!(kind, Kind::Dungeon);
    if kind_needs_door && !markers.iter().any(|(k, _)| *k == Marker::Door) {
        return Err(PrefabError::NoDoor);
    }

    Ok(Prefab {
        name,
        kind,
        w: w as i32,
        h: rows.len() as i32,
        tiles,
        markers,
    })
}

/// Renders a prefab back to its text form. Round-tripping is what lets the
/// editor open a generated map and a generator consume an edited one.
pub fn render(p: &Prefab) -> String {
    let mut out = format!(
        "name: {}\nkind: {}\n---\n",
        p.name,
        match p.kind {
            Kind::Arena => "arena",
            Kind::Room => "room",
            Kind::Dungeon => "dungeon",
        }
    );
    for y in 0..p.h {
        for x in 0..p.w {
            let pos = Pos::new(x, y);
            let marker = p.markers.iter().find(|(_, q)| *q == pos).map(|(k, _)| *k);
            out.push(match marker {
                Some(Marker::PlayerStart) => '@',
                Some(Marker::Warden) => 'W',
                Some(Marker::Wretch) => 'w',
                Some(Marker::Door) => '+',
                Some(Marker::Arena) => '=',
                None => match p.tile(pos) {
                    Tile::Wall => '#',
                    Tile::Floor => '.',
                    Tile::Rubble => ',',
                    Tile::Brazier => '*',
                },
            });
        }
        out.push('\n');
    }
    out
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

/// Everything wrong with a prefab that parsing alone cannot catch.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Issue {
    NoPlayerStart,
    ManyPlayerStarts(usize),
    WardenCount(usize),
    NoArena,
    /// The single failure that ruins a dungeon silently: you can walk the whole
    /// map and never reach the boss.
    WardenUnreachable,
    MarkerInWall(Pos),
    DoorNotOnEdge(Pos),
}

impl core::fmt::Display for Issue {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Issue::NoPlayerStart => write!(f, "no @ player start"),
            Issue::ManyPlayerStarts(n) => write!(f, "{n} player starts, expected one"),
            Issue::WardenCount(n) => write!(f, "{n} wardens, expected exactly one"),
            Issue::NoArena => write!(f, "no = tiles marking the boss arena"),
            Issue::WardenUnreachable => write!(f, "the warden cannot be walked to from the start"),
            Issue::MarkerInWall(p) => write!(f, "a marker sits inside a wall at {},{}", p.x, p.y),
            Issue::DoorNotOnEdge(p) => write!(f, "the door at {},{} is not on the edge", p.x, p.y),
        }
    }
}

/// Checks a prefab is playable. Parsing proves the text is well formed; this
/// proves the room is not a trap.
pub fn validate(p: &Prefab) -> Vec<Issue> {
    let mut out = Vec::new();

    for (_, pos) in &p.markers {
        if p.tile(*pos) == Tile::Wall {
            out.push(Issue::MarkerInWall(*pos));
        }
    }

    if p.kind != Kind::Dungeon {
        for d in p.doors() {
            if d.x != 0 && d.y != 0 && d.x != p.w - 1 && d.y != p.h - 1 {
                out.push(Issue::DoorNotOnEdge(d));
            }
        }
    }

    let wardens = p.markers_of(Marker::Warden).count();
    if p.kind != Kind::Room && wardens != 1 {
        out.push(Issue::WardenCount(wardens));
    }

    if p.kind == Kind::Dungeon {
        let starts = p.markers_of(Marker::PlayerStart).count();
        match starts {
            0 => out.push(Issue::NoPlayerStart),
            1 => {}
            n => out.push(Issue::ManyPlayerStarts(n)),
        }
        if p.markers_of(Marker::Arena).next().is_none() {
            out.push(Issue::NoArena);
        }
        if let (Some(start), Some(warden)) = (
            p.markers_of(Marker::PlayerStart).next(),
            p.markers_of(Marker::Warden).next(),
        ) {
            if !reachable(p, start, warden) {
                out.push(Issue::WardenUnreachable);
            }
        }
    }

    out
}

fn reachable(p: &Prefab, from: Pos, to: Pos) -> bool {
    let idx = |q: Pos| (q.y * p.w + q.x) as usize;
    let mut seen = vec![false; (p.w * p.h) as usize];
    let mut queue = vec![from];
    seen[idx(from)] = true;
    while let Some(q) = queue.pop() {
        if q == to {
            return true;
        }
        for n in q.neighbors() {
            if n.x < 0 || n.y < 0 || n.x >= p.w || n.y >= p.h {
                continue;
            }
            if p.tile(n) != Tile::Wall && !seen[idx(n)] {
                seen[idx(n)] = true;
                queue.push(n);
            }
        }
    }
    false
}

/// Bounding box of the arena markers, as (x, y, w, h).
pub fn arena_box(p: &Prefab) -> Option<(i32, i32, i32, i32)> {
    let mut it = p.markers_of(Marker::Arena);
    let first = it.next()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
    for q in it {
        x0 = x0.min(q.x);
        y0 = y0.min(q.y);
        x1 = x1.max(q.x);
        y1 = y1.max(q.y);
    }
    Some((x0, y0, x1 - x0 + 1, y1 - y0 + 1))
}

/// A stable 64-bit fingerprint of the map text.
///
/// A run on a shared dungeon is `(fingerprint, seed, actions)`. Without the
/// fingerprint a leaderboard entry could be forged by widening a corridor after
/// the fact; with it, the server replays against the exact map or rejects.
/// FNV-1a: tiny, deterministic, and no dependency — it guards against
/// accidental mismatch, not against a determined forger.
pub fn fingerprint(src: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in src.bytes() {
        // Line endings must not change the identity of a map that round-trips
        // through a text box or a Windows editor.
        if b == b'\r' {
            continue;
        }
        h ^= b as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h
}
