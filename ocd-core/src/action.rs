//! The only possible inputs. A run is exactly `(seed, Vec<Action>)`.

use crate::geom::Pos;
use crate::state::SpellId;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(tag = "type", rename_all = "camelCase")
)]
pub enum Action {
    /// Move to a tile reachable with the remaining action points.
    MoveTo {
        to: Pos,
    },
    /// Melee attack on an adjacent tile.
    Attack {
        target: Pos,
    },
    Cast {
        spell: SpellId,
        target: Pos,
    },
    EndTurn,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(tag = "error", rename_all = "camelCase")
)]
pub enum RuleError {
    GameOver,
    NotPlayerPhase,
    OutOfBounds,
    Blocked,
    Unreachable,
    NotEnoughAp,
    NotEnoughEmber,
    OnCooldown,
    NoTarget,
    OutOfRange,
}

impl core::fmt::Display for RuleError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let s = match self {
            RuleError::GameOver => "the run is over",
            RuleError::NotPlayerPhase => "not the player's phase",
            RuleError::OutOfBounds => "outside the grid",
            RuleError::Blocked => "tile is blocked",
            RuleError::Unreachable => "tile is out of movement range",
            RuleError::NotEnoughAp => "not enough action points",
            RuleError::NotEnoughEmber => "not enough ember",
            RuleError::OnCooldown => "spell is on cooldown",
            RuleError::NoTarget => "no target on that tile",
            RuleError::OutOfRange => "target is out of range",
        };
        f.write_str(s)
    }
}
