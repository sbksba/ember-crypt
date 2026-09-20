//! Grid geometry. No screen concepts live here: the isometric projection is
//! entirely the renderer's business.

pub const W: i32 = 7;
pub const H: i32 = 7;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Pos {
    pub x: i32,
    pub y: i32,
}

impl Pos {
    pub const fn new(x: i32, y: i32) -> Self {
        Pos { x, y }
    }

    pub fn in_bounds(self) -> bool {
        self.x >= 0 && self.y >= 0 && self.x < W && self.y < H
    }

    /// Manhattan distance: movement is orthogonal, never diagonal.
    pub fn manhattan(self, other: Pos) -> i32 {
        (self.x - other.x).abs() + (self.y - other.y).abs()
    }

    pub fn adjacent(self, other: Pos) -> bool {
        self.manhattan(other) == 1
    }

    pub fn neighbors(self) -> impl Iterator<Item = Pos> {
        const D: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
        D.iter()
            .map(move |(dx, dy)| Pos::new(self.x + dx, self.y + dy))
            .filter(|p| p.in_bounds())
    }

    /// Unit direction if the two tiles are axis-aligned, otherwise `None`.
    pub fn dir_to(self, other: Pos) -> Option<Dir> {
        if self == other {
            return None;
        }
        match (other.x - self.x, other.y - self.y) {
            (0, d) if d < 0 => Some(Dir::N),
            (0, _) => Some(Dir::S),
            (d, 0) if d < 0 => Some(Dir::W),
            (_, 0) => Some(Dir::E),
            _ => None,
        }
    }

    pub fn step(self, d: Dir) -> Pos {
        let (dx, dy) = d.delta();
        Pos::new(self.x + dx, self.y + dy)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Dir {
    N,
    E,
    S,
    W,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::N, Dir::E, Dir::S, Dir::W];

    pub fn delta(self) -> (i32, i32) {
        match self {
            Dir::N => (0, -1),
            Dir::E => (1, 0),
            Dir::S => (0, 1),
            Dir::W => (-1, 0),
        }
    }
}
