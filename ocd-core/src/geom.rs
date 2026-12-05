//! Grid geometry. No screen concepts live here: the isometric projection is
//! entirely the renderer's business.
//!
//! The grid used to be a pair of compile-time constants. It is now sized at
//! run time, because the dungeon is generated rather than hand-drawn, so bounds
//! and indexing live on `Dims` and travel with the state.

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

    /// Manhattan distance: movement is orthogonal, never diagonal.
    pub fn manhattan(self, other: Pos) -> i32 {
        (self.x - other.x).abs() + (self.y - other.y).abs()
    }

    /// Chebyshev distance. Sight is not blocked by corners the way movement is,
    /// so the vision radius is a square, not a diamond.
    pub fn chebyshev(self, other: Pos) -> i32 {
        (self.x - other.x).abs().max((self.y - other.y).abs())
    }

    pub fn adjacent(self, other: Pos) -> bool {
        self.manhattan(other) == 1
    }

    /// The four orthogonal neighbours, unfiltered. Callers clip against `Dims`.
    pub fn neighbors(self) -> impl Iterator<Item = Pos> {
        const D: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
        D.iter()
            .map(move |(dx, dy)| Pos::new(self.x + dx, self.y + dy))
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

/// Grid dimensions, plus the indexing every tile vector shares.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Dims {
    pub w: i32,
    pub h: i32,
}

impl Dims {
    pub const fn new(w: i32, h: i32) -> Self {
        Dims { w, h }
    }

    pub fn contains(&self, p: Pos) -> bool {
        p.x >= 0 && p.y >= 0 && p.x < self.w && p.y < self.h
    }

    /// Index into a tile vector. Callers must check `contains` first.
    pub fn index(&self, p: Pos) -> usize {
        (p.y * self.w + p.x) as usize
    }

    pub fn len(&self) -> usize {
        (self.w * self.h) as usize
    }

    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    /// Every tile, in row-major order — the same order as the tile vectors.
    pub fn iter(&self) -> impl Iterator<Item = Pos> + '_ {
        (0..self.h).flat_map(move |y| (0..self.w).map(move |x| Pos::new(x, y)))
    }
}

/// An axis-aligned block of tiles. Rooms and the boss arena are both rects.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }

    pub fn contains(&self, p: Pos) -> bool {
        p.x >= self.x && p.y >= self.y && p.x < self.x + self.w && p.y < self.y + self.h
    }

    pub fn center(&self) -> Pos {
        Pos::new(self.x + self.w / 2, self.y + self.h / 2)
    }

    /// True when the two rects touch or overlap, counting a `margin` of empty
    /// tiles around each. Rooms need that margin or their walls merge.
    pub fn touches(&self, other: &Rect, margin: i32) -> bool {
        self.x - margin < other.x + other.w
            && other.x - margin < self.x + self.w
            && self.y - margin < other.y + other.h
            && other.y - margin < self.y + self.h
    }

    pub fn iter(&self) -> impl Iterator<Item = Pos> + '_ {
        (self.y..self.y + self.h)
            .flat_map(move |y| (self.x..self.x + self.w).map(move |x| Pos::new(x, y)))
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
