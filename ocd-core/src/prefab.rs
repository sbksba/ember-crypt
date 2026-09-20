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
    Room,
    Arena,
}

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
    RaggedRow { row: usize, width: usize, expected: usize },
    UnknownGlyph { row: usize, col: usize, glyph: char },
    NoDoor,
}

impl core::fmt::Display for PrefabError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            PrefabError::MissingSeparator => write!(f, "missing the --- separator"),
            PrefabError::MissingName => write!(f, "missing a name: line"),
            PrefabError::UnknownKind(k) => write!(f, "unknown kind: {k}"),
            PrefabError::Empty => write!(f, "the grid is empty"),
            PrefabError::RaggedRow { row, width, expected } => {
                write!(f, "row {row} is {width} wide, expected {expected}")
            }
            PrefabError::UnknownGlyph { row, col, glyph } => {
                write!(f, "unknown glyph {glyph:?} at row {row}, column {col}")
            }
            PrefabError::NoDoor => write!(f, "no + door, so nothing can connect to it"),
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
    let (head, body) = src.split_once("\n---").ok_or(PrefabError::MissingSeparator)?;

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

    if !markers.iter().any(|(k, _)| *k == Marker::Door) {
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
