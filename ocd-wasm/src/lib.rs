//! Browser bindings. This layer holds **no rules**: it only translates. If a
//! gameplay decision shows up here, it is in the wrong place and belongs down
//! in `ocd-core`.

use ocd_core::event::Phase;
use ocd_core::prefab::{self, Kind as PrefabKind};
use ocd_core::rules::{legal_actions, reachable_tiles};
use ocd_core::share;
use ocd_core::state::{Entity, Tile};
use ocd_core::{apply, new_game, new_game_from, Action, Event, State};
use ocd_core::{Dims, Rect};
use serde::Serialize;
use wasm_bindgen::prelude::*;

/// Projection of `State` towards the browser.
///
/// `State` carries the PRNG: four `u64` values almost always above
/// `Number.MAX_SAFE_INTEGER`, which JavaScript cannot represent. The view has no
/// use for them — only the engine does — so we do not send them at all rather
/// than converting them to `BigInt` for nothing.
///
/// This filtering is also the reason this layer exists: `State` stays faithful
/// on the Rust side, and the boundary only carries what the renderer consumes.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct View<'a> {
    dims: Dims,
    /// Currently lit tiles, indexed like `tiles`. The renderer draws nothing
    /// else, so the dark stays dark.
    visible: &'a [bool],
    arena: Rect,
    arena_entered: Option<u32>,
    turn: u32,
    phase: Phase,
    ap: u32,
    ember: u32,
    cooldowns: [u32; 3],
    tiles: &'a [Tile],
    entities: &'a [Entity],
    victory: Option<bool>,
}

impl<'a> From<&'a State> for View<'a> {
    fn from(s: &'a State) -> Self {
        View {
            dims: s.dims,
            visible: &s.visible,
            arena: s.arena,
            arena_entered: s.arena_entered,
            turn: s.turn,
            phase: s.phase,
            ap: s.ap,
            ember: s.ember,
            cooldowns: s.cooldowns,
            tiles: &s.tiles,
            entities: &s.entities,
            victory: s.victory,
        }
    }
}

/// What the view receives after every action: the new state *and* the story of
/// what just happened. The view animates the story, then settles on the state.
#[derive(Serialize)]
struct Outcome<'a> {
    events: &'a [Event],
    state: View<'a>,
}

/// Verdict of a revalidated run. We do not return the full state: only the
/// outcome matters to the caller.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Verdict {
    victory: Option<bool>,
    turns: u32,
    player_hp: u32,
}

#[derive(Serialize)]
struct Hints {
    /// Tiles reachable with the remaining action points.
    reachable: Vec<ocd_core::Pos>,
    /// Tiles threatened by an announced lance.
    danger: Vec<ocd_core::Pos>,
    actions: Vec<Action>,
}

/// Safety net: should a `u64` cross after all, it arrives as a `BigInt` instead
/// of failing the whole serialization.
fn to_js<T: Serialize>(v: &T) -> Result<JsValue, JsValue> {
    let ser = serde_wasm_bindgen::Serializer::new().serialize_large_number_types_as_bigints(true);
    v.serialize(&ser)
        .map_err(|e| JsValue::from_str(&e.to_string()))
}

#[wasm_bindgen]
pub struct Game {
    state: State,
    /// Action log. With the seed, it is enough to replay the whole run.
    log: Vec<Action>,
    /// Identity of the map this run is being played on. `None` means the
    /// generated dungeon; a community map carries its fingerprint, so a score
    /// is `(fingerprint, seed, actions)` and cannot be moved to another map.
    map: Option<u64>,
}

#[wasm_bindgen]
impl Game {
    #[wasm_bindgen(constructor)]
    pub fn new(seed: f64) -> Game {
        Game {
            state: new_game(seed as u64),
            log: Vec::new(),
            map: None,
        }
    }

    /// Builds a run on a community map. The text is untrusted: it is parsed and
    /// validated here, and every failure comes back as a readable message
    /// rather than a panic across the wasm boundary.
    #[wasm_bindgen(js_name = fromMap)]
    pub fn from_map(text: &str, seed: f64) -> Result<Game, JsValue> {
        let plan = prefab::parse(text).map_err(|e| JsValue::from_str(&e.to_string()))?;
        if plan.kind != PrefabKind::Dungeon {
            return Err(JsValue::from_str(&format!(
                "this is a {:?}, not a dungeon",
                plan.kind
            )));
        }
        let state = new_game_from(seed as u64, &plan).map_err(|issues| {
            let joined: Vec<String> = issues.iter().map(|i| i.to_string()).collect();
            JsValue::from_str(&joined.join("; "))
        })?;
        Ok(Game {
            state,
            log: Vec::new(),
            map: Some(prefab::fingerprint(text)),
        })
    }

    /// Fingerprint of the map, as hex, or an empty string for a generated run.
    #[wasm_bindgen(getter, js_name = mapId)]
    pub fn map_id(&self) -> String {
        self.map.map(|h| format!("{h:016x}")).unwrap_or_default()
    }

    /// Current state, for the initial render or a resynchronisation.
    pub fn snapshot(&self) -> Result<JsValue, JsValue> {
        to_js(&View::from(&self.state))
    }

    /// Everything the UI needs to highlight and grey out. The interface never
    /// reimplements a rule: it asks.
    pub fn hints(&self) -> Result<JsValue, JsValue> {
        let reachable = if self.state.victory.is_none() {
            reachable_tiles(&self.state, self.state.player().pos, self.state.ap)
        } else {
            Vec::new()
        };
        to_js(&Hints {
            reachable,
            danger: self.state.danger_tiles(),
            actions: legal_actions(&self.state),
        })
    }

    /// Applies an action. An illegal action throws a JS exception carrying the
    /// error code, which the UI can surface as is.
    #[wasm_bindgen(js_name = applyAction)]
    pub fn apply_action(&mut self, action: JsValue) -> Result<JsValue, JsValue> {
        let action: Action = serde_wasm_bindgen::from_value(action)
            .map_err(|e| JsValue::from_str(&format!("unreadable action: {e}")))?;

        match apply(&self.state, action) {
            Ok((next, events)) => {
                let out = to_js(&Outcome {
                    events: &events,
                    state: View::from(&next),
                })?;
                self.state = next;
                self.log.push(action);
                Ok(out)
            }
            Err(e) => Err(to_js(&e)?),
        }
    }

    /// Undoes the last action by replaying the truncated log. Determinism makes
    /// this free: there is no undo stack to maintain.
    pub fn undo(&mut self) -> Result<JsValue, JsValue> {
        if self.log.is_empty() {
            return self.snapshot();
        }
        self.log.pop();
        let log = self.log.clone();
        self.state = ocd_core::replay(self.state.seed, &log)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        self.snapshot()
    }

    /// Full log, to post to the server at the end of a run.
    #[wasm_bindgen(js_name = replayLog)]
    pub fn replay_log(&self) -> Result<JsValue, JsValue> {
        to_js(&self.log)
    }

    #[wasm_bindgen(getter)]
    pub fn seed(&self) -> f64 {
        self.state.seed as f64
    }
}

/// Turns a share code back into map text. Separate from `Game::fromMap` so the
/// UI can show what a link contains before committing to playing it.
#[wasm_bindgen(js_name = decodeShare)]
pub fn decode_share(code: &str) -> Result<String, JsValue> {
    share::decode(code).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[wasm_bindgen(js_name = encodeShare)]
pub fn encode_share(text: &str) -> String {
    share::encode(text)
}

/// Parses and validates without building a run, for an editor or an import box.
#[wasm_bindgen(js_name = inspectMap)]
pub fn inspect_map(text: &str) -> Result<JsValue, JsValue> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Report {
        name: String,
        kind: PrefabKind,
        w: i32,
        h: i32,
        fingerprint: String,
        issues: Vec<String>,
    }
    let p = prefab::parse(text).map_err(|e| JsValue::from_str(&e.to_string()))?;
    to_js(&Report {
        name: p.name.clone(),
        kind: p.kind,
        w: p.w,
        h: p.h,
        fingerprint: format!("{:016x}", prefab::fingerprint(text)),
        issues: prefab::validate(&p).iter().map(|i| i.to_string()).collect(),
    })
}

/// Revalidates a run from `(seed, actions)`. Same function a server would call:
/// a score is only accepted if it replays.
#[wasm_bindgen]
pub fn verify(seed: f64, actions: JsValue) -> Result<JsValue, JsValue> {
    let actions: Vec<Action> =
        serde_wasm_bindgen::from_value(actions).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let state =
        ocd_core::replay(seed as u64, &actions).map_err(|e| JsValue::from_str(&e.to_string()))?;
    to_js(&Verdict {
        victory: state.victory,
        turns: state.turn,
        player_hp: state.player().hp,
    })
}
