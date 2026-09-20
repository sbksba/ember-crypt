//! The event stream: the bridge between logic (instantaneous) and presentation
//! (spread over time).
//!
//! Golden rule: no durations, no milliseconds here. The core describes *what
//! happened*; the view decides *how long it takes on screen*. That separation
//! is what keeps tests and replay trivial.

use crate::geom::Pos;
use crate::state::{EntityId, Kind, SpellId};

#[derive(Clone, PartialEq, Eq, Debug)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(tag = "type", rename_all = "camelCase")
)]
pub enum Event {
    /// A full round begins (player phase).
    TurnStarted {
        turn: u32,
        ap: u32,
        ember: u32,
    },
    /// Tile-by-tile path, starting tile included. The view interpolates between
    /// consecutive tiles.
    Moved {
        who: EntityId,
        path: Vec<Pos>,
    },
    /// Melee wind-up, so the swing can play before damage lands.
    AttackSwing {
        who: EntityId,
        target: EntityId,
        at: Pos,
    },
    SpellCast {
        who: EntityId,
        spell: SpellId,
        from: Pos,
        to: Pos,
        /// Tiles the effect touches (area, line, or landing tile).
        area: Vec<Pos>,
    },
    Damaged {
        who: EntityId,
        amount: u32,
        remaining: u32,
        crit: bool,
    },
    Healed {
        who: EntityId,
        amount: u32,
        remaining: u32,
    },
    Died {
        who: EntityId,
        at: Pos,
    },
    Spawned {
        who: EntityId,
        kind: Kind,
        at: Pos,
    },
    /// The warden announces its flame lance; the view paints the threatened
    /// tiles red for the whole following round.
    Telegraph {
        who: EntityId,
        area: Vec<Pos>,
    },
    /// The telegraphed lance goes off.
    LanceFired {
        who: EntityId,
        area: Vec<Pos>,
    },
    Blocked {
        who: EntityId,
        at: Pos,
    },
    /// A sleeper noticed the player. Emitted once per creature.
    Awoken {
        who: EntityId,
        at: Pos,
    },
    /// The player crossed into the boss room. This is what starts the clock.
    ArenaEntered {
        turn: u32,
    },
    /// The embers die down. From a given round on, the crypt drains the player,
    /// harder and harder. This is the run's clock: without it you could flee
    /// forever on a 7x7 grid.
    EmbersDying {
        damage: u32,
    },
    EmberChanged {
        value: u32,
        delta: i32,
    },
    ApChanged {
        value: u32,
    },
    PhaseChanged {
        phase: Phase,
    },
    GameOver {
        victory: bool,
        turns: u32,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum Phase {
    Player,
    Enemies,
    Over,
}
