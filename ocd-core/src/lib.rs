//! # ocd-core
//!
//! Rules engine for "The Ember Crypt". No dependency on rendering, networking
//! or the clock.
//!
//! Two guarantees carry the rest of the project:
//!
//! 1. **Determinism.** A run is exactly `(seed, Vec<Action>)`. `rules::replay`
//!    rebuilds the state bit for bit. From that you get undo, replay, and
//!    server-side anti-cheat validation without duplicating a single rule.
//! 2. **Event stream.** `apply` returns not just the new state but the story of
//!    what happened. The renderer animates that story; it never has to guess an
//!    animation by diffing two states.

pub mod action;
pub mod event;
pub mod fov;
pub mod geom;
pub mod level;
pub mod prefab;
pub mod rng;
pub mod rules;
pub mod share;
pub mod state;

pub use action::{Action, RuleError};
pub use event::{Event, Phase};
pub use geom::{Dims, Dir, Pos, Rect};
pub use level::{new_game, new_game_from};
pub use prefab::Prefab;
pub use rules::{apply, legal_actions, replay};
pub use state::{Entity, EntityId, Kind, SpellId, State, Tile};
