//! The complete run state. Serializable, cloneable, comparable: that is what
//! makes replay and property tests possible.

use crate::event::Phase;
use crate::geom::{Pos, H, W};
use crate::rng::Rng;

pub type EntityId = u32;

pub const PLAYER: EntityId = 0;

pub const MAX_AP: u32 = 3;
/// A melee swing costs 2 AP, so you cannot chain three attacks in one round.
/// That forces a choice between pressure and repositioning.
pub const ATTACK_AP: u32 = 2;
pub const MAX_EMBER: u32 = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum Tile {
    Floor,
    /// Wall or pillar: blocks movement and projectiles.
    Wall,
    /// Brazier: grants +1 ember when you start a round standing on it.
    Brazier,
    /// Rubble: passable, but costs 2 AP to enter.
    Rubble,
}

impl Tile {
    pub fn walkable(self) -> bool {
        !matches!(self, Tile::Wall)
    }
    pub fn blocks_line(self) -> bool {
        matches!(self, Tile::Wall)
    }
    pub fn move_cost(self) -> u32 {
        match self {
            Tile::Rubble => 2,
            _ => 1,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum Kind {
    Player,
    /// Minion: steps one tile and strikes in melee.
    Wretch,
    /// Boss: alternates melee and a telegraphed flame lance.
    Warden,
}

impl Kind {
    pub fn max_hp(self) -> u32 {
        match self {
            Kind::Player => 14,
            Kind::Wretch => 4,
            Kind::Warden => 24,
        }
    }
    pub fn damage(self) -> u32 {
        match self {
            Kind::Player => 3,
            Kind::Wretch => 2,
            Kind::Warden => 3,
        }
    }
    pub fn is_enemy(self) -> bool {
        !matches!(self, Kind::Player)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum SpellId {
    /// Firebolt: straight line, range 4, 3 damage. 1 ember, 1 AP.
    Firebolt,
    /// Frost nova: every adjacent enemy takes 2 damage and loses its next turn.
    /// 2 ember, 2 AP.
    FrostNova,
    /// Blink: teleport up to 3 tiles. 1 ember, 1 AP.
    Blink,
}

impl SpellId {
    pub const ALL: [SpellId; 3] = [SpellId::Firebolt, SpellId::FrostNova, SpellId::Blink];

    pub fn ap_cost(self) -> u32 {
        match self {
            SpellId::Firebolt => 1,
            SpellId::FrostNova => 2,
            SpellId::Blink => 1,
        }
    }
    pub fn ember_cost(self) -> u32 {
        match self {
            SpellId::Firebolt => 1,
            SpellId::FrostNova => 2,
            SpellId::Blink => 1,
        }
    }
    pub fn range(self) -> i32 {
        match self {
            SpellId::Firebolt => 4,
            SpellId::FrostNova => 1,
            SpellId::Blink => 3,
        }
    }
    /// Rounds of cooldown after casting.
    pub fn cooldown(self) -> u32 {
        match self {
            SpellId::Firebolt => 0,
            SpellId::FrostNova => 2,
            SpellId::Blink => 1,
        }
    }
    pub fn index(self) -> usize {
        match self {
            SpellId::Firebolt => 0,
            SpellId::FrostNova => 1,
            SpellId::Blink => 2,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub struct Entity {
    pub id: EntityId,
    pub kind: Kind,
    pub pos: Pos,
    pub hp: u32,
    pub max_hp: u32,
    /// Loses its action next round (frost nova).
    pub slowed: bool,
    /// Tiles of the upcoming flame lance (warden only).
    pub telegraph: Vec<Pos>,
}

impl Entity {
    pub fn new(id: EntityId, kind: Kind, pos: Pos) -> Self {
        Entity {
            id,
            kind,
            pos,
            hp: kind.max_hp(),
            max_hp: kind.max_hp(),
            slowed: false,
            telegraph: Vec::new(),
        }
    }
    pub fn alive(&self) -> bool {
        self.hp > 0
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub struct State {
    pub seed: u64,
    pub rng: Rng,
    pub turn: u32,
    pub phase: Phase,
    pub ap: u32,
    pub ember: u32,
    /// Remaining cooldown per spell, indexed by `SpellId::index`.
    pub cooldowns: [u32; 3],
    pub tiles: Vec<Tile>,
    pub entities: Vec<Entity>,
    pub next_id: EntityId,
    pub victory: Option<bool>,
}

impl State {
    pub fn tile(&self, p: Pos) -> Tile {
        if !p.in_bounds() {
            return Tile::Wall;
        }
        self.tiles[(p.y * W + p.x) as usize]
    }

    pub fn set_tile(&mut self, p: Pos, t: Tile) {
        if p.in_bounds() {
            self.tiles[(p.y * W + p.x) as usize] = t;
        }
    }

    pub fn entity_at(&self, p: Pos) -> Option<&Entity> {
        self.entities.iter().find(|e| e.alive() && e.pos == p)
    }

    pub fn get(&self, id: EntityId) -> Option<&Entity> {
        self.entities.iter().find(|e| e.id == id)
    }

    pub fn get_mut(&mut self, id: EntityId) -> Option<&mut Entity> {
        self.entities.iter_mut().find(|e| e.id == id)
    }

    pub fn player(&self) -> &Entity {
        self.get(PLAYER).expect("the player always exists")
    }

    /// A free tile is walkable and unoccupied.
    pub fn free(&self, p: Pos) -> bool {
        p.in_bounds() && self.tile(p).walkable() && self.entity_at(p).is_none()
    }

    pub fn enemies_alive(&self) -> usize {
        self.entities
            .iter()
            .filter(|e| e.alive() && e.kind.is_enemy())
            .count()
    }

    pub fn boss(&self) -> Option<&Entity> {
        self.entities
            .iter()
            .find(|e| e.kind == Kind::Warden && e.alive())
    }

    /// Every tile under an active telegraph, for highlighting.
    pub fn danger_tiles(&self) -> Vec<Pos> {
        self.entities
            .iter()
            .filter(|e| e.alive())
            .flat_map(|e| e.telegraph.iter().copied())
            .collect()
    }

    pub fn dimensions(&self) -> (i32, i32) {
        (W, H)
    }
}
