//! The transitions. Everything is here, and nothing else is: no time, no
//! rendering, no I/O.
//!
//! Single entry point:
//! `apply(&State, Action) -> Result<(State, Vec<Event>), RuleError>`

use crate::action::{Action, RuleError};
use crate::event::{Event, Phase};
use crate::fov;
use crate::geom::{Dims, Dir, Pos};
use crate::state::{
    Entity, EntityId, Kind, SpellId, State, Tile, ATTACK_AP, MAX_AP, MAX_EMBER, PLAYER, SIGHT,
};

const CRIT_PERCENT: u32 = 20;
const LANCE_DAMAGE: u32 = 4;
const SPAWN_EVERY: u32 = 3;
/// Rounds spent inside the arena before the crypt starts draining the player.
/// The clock is relative to arrival, not to the start of the run: exploring a
/// dungeon must not eat the budget meant for the boss fight.
const DECAY_FROM: u32 = 8;
/// How many rounds between each increase of the drain.
const DECAY_STEP: u32 = 3;

// ---------------------------------------------------------------------------
// Movement
// ---------------------------------------------------------------------------

/// Cost to enter a tile, and the tile it was reached from (`None` at the
/// origin).
pub type Step = (u32, Option<Pos>);

/// Dijkstra result, indexed by tile: `None` means unreachable within budget.
pub type Reach = Vec<Option<Step>>;

/// Dijkstra over the grid (rubble costs 2). Returns, for every tile, the
/// cheapest cost and the tile it was reached from.
pub fn reach(state: &State, from: Pos, budget: u32) -> Reach {
    let dims = state.dims;
    let mut best: Reach = vec![None; dims.len()];
    best[dims.index(from)] = Some((0, None));

    // Naive priority queue: the grid holds 49 tiles, which is plenty, and it
    // keeps the visit order perfectly deterministic.
    let mut frontier = vec![(0u32, from)];
    while !frontier.is_empty() {
        let (i, &(cost, pos)) = frontier
            .iter()
            .enumerate()
            .min_by_key(|(_, (c, p))| (*c, p.y, p.x))
            .unwrap();
        frontier.remove(i);

        if best[dims.index(pos)]
            .map(|(c, _)| c < cost)
            .unwrap_or(false)
        {
            continue;
        }
        for nb in pos.neighbors() {
            let tile = state.tile(nb);
            if !tile.walkable() {
                continue;
            }
            // Creatures are not walked through.
            if state.entity_at(nb).is_some() {
                continue;
            }
            let nc = cost + tile.move_cost();
            if nc > budget {
                continue;
            }
            if best[dims.index(nb)].map(|(c, _)| nc < c).unwrap_or(true) {
                best[dims.index(nb)] = Some((nc, Some(pos)));
                frontier.push((nc, nb));
            }
        }
    }
    best
}

fn rebuild_path(dims: Dims, best: &[Option<Step>], from: Pos, to: Pos) -> Option<Vec<Pos>> {
    best[dims.index(to)]?;
    let mut path = vec![to];
    let mut cur = to;
    while cur != from {
        let (_, prev) = best[dims.index(cur)]?;
        cur = prev?;
        path.push(cur);
    }
    path.reverse();
    Some(path)
}

/// Every tile reachable within `budget`, excluding the starting tile.
pub fn reachable_tiles(state: &State, from: Pos, budget: u32) -> Vec<Pos> {
    let best = reach(state, from, budget);
    let dims = state.dims;
    state
        .dims
        .iter()
        .filter(|p| *p != from && best[dims.index(*p)].is_some())
        .collect()
}

// ---------------------------------------------------------------------------
// Lines of sight
// ---------------------------------------------------------------------------

/// Tiles walked from `from` along `dir`, up to `range` tiles or until the first
/// wall (exclusive).
pub fn ray(state: &State, from: Pos, dir: Dir, range: i32) -> Vec<Pos> {
    let mut out = Vec::new();
    let mut cur = from;
    for _ in 0..range {
        cur = cur.step(dir);
        if !state.dims.contains(cur) || state.tile(cur).blocks_line() {
            break;
        }
        out.push(cur);
    }
    out
}

/// Firebolt path: stops on the first creature hit.
fn bolt_path(state: &State, from: Pos, dir: Dir, range: i32) -> (Vec<Pos>, Option<EntityId>) {
    let mut out = Vec::new();
    let mut hit = None;
    let mut cur = from;
    for _ in 0..range {
        cur = cur.step(dir);
        if !state.dims.contains(cur) || state.tile(cur).blocks_line() {
            break;
        }
        out.push(cur);
        if let Some(e) = state.entity_at(cur) {
            hit = Some(e.id);
            break;
        }
    }
    (out, hit)
}

// ---------------------------------------------------------------------------
// Damage
// ---------------------------------------------------------------------------

fn deal_damage(state: &mut State, target: EntityId, amount: u32, crit: bool, out: &mut Vec<Event>) {
    let (remaining, pos, dead) = {
        let Some(e) = state.get_mut(target) else {
            return;
        };
        if !e.alive() {
            return;
        }
        e.hp = e.hp.saturating_sub(amount);
        (e.hp, e.pos, e.hp == 0)
    };
    out.push(Event::Damaged {
        who: target,
        amount,
        remaining,
        crit,
    });
    if dead {
        out.push(Event::Died {
            who: target,
            at: pos,
        });
        if let Some(e) = state.get_mut(target) {
            e.telegraph.clear();
        }
    }
}

/// Recomputes what the player can see, wakes whatever is now in plain sight,
/// and fires the arena trigger. Called after every player displacement and at
/// the start of each round.
fn refresh_sight(s: &mut State, out: &mut Vec<Event>) {
    let eye = s.player().pos;
    s.visible = fov::compute(s, eye, SIGHT);

    let newly: Vec<(EntityId, Pos)> = s
        .entities
        .iter()
        .filter(|e| e.alive() && e.kind.is_enemy() && !e.awake && s.is_visible(e.pos))
        .map(|e| (e.id, e.pos))
        .collect();
    for (id, at) in newly {
        if let Some(e) = s.get_mut(id) {
            e.awake = true;
        }
        out.push(Event::Awoken { who: id, at });
    }

    if s.arena_entered.is_none() && s.in_arena(eye) {
        s.arena_entered = Some(s.turn);
        out.push(Event::ArenaEntered { turn: s.turn });
        // Everything in the boss room rouses at once. Walking in is the
        // commitment; there is no picking the guards off from the doorway.
        let ids: Vec<EntityId> = s
            .entities
            .iter()
            .filter(|e| e.alive() && e.kind.is_enemy() && s.in_arena(e.pos) && !e.awake)
            .map(|e| e.id)
            .collect();
        for id in ids {
            let at = s.get(id).map(|e| e.pos).unwrap_or(eye);
            s.get_mut(id).unwrap().awake = true;
            out.push(Event::Awoken { who: id, at });
        }
    }
}

fn check_game_over(state: &mut State, out: &mut Vec<Event>) -> bool {
    if state.victory.is_some() {
        return true;
    }
    if !state.player().alive() {
        state.victory = Some(false);
        state.phase = Phase::Over;
        out.push(Event::GameOver {
            victory: false,
            turns: state.turn,
        });
        return true;
    }
    if state.boss().is_none() {
        state.victory = Some(true);
        state.phase = Phase::Over;
        out.push(Event::GameOver {
            victory: true,
            turns: state.turn,
        });
        return true;
    }
    false
}

// ---------------------------------------------------------------------------
// Main transition
// ---------------------------------------------------------------------------

pub fn apply(state: &State, action: Action) -> Result<(State, Vec<Event>), RuleError> {
    if state.victory.is_some() {
        return Err(RuleError::GameOver);
    }
    if state.phase != Phase::Player {
        return Err(RuleError::NotPlayerPhase);
    }

    let mut s = state.clone();
    let mut out = Vec::new();

    match action {
        Action::MoveTo { to } => player_move(&mut s, to, &mut out)?,
        Action::Attack { target } => player_attack(&mut s, target, &mut out)?,
        Action::Cast { spell, target } => player_cast(&mut s, spell, target, &mut out)?,
        Action::EndTurn => end_turn(&mut s, &mut out),
    }

    check_game_over(&mut s, &mut out);
    Ok((s, out))
}

fn player_move(s: &mut State, to: Pos, out: &mut Vec<Event>) -> Result<(), RuleError> {
    if !s.dims.contains(to) {
        return Err(RuleError::OutOfBounds);
    }
    // You cannot walk to a tile you have never laid eyes on. Path-finding
    // through the dark would hand the player a map they have not earned.
    if !s.is_visible(to) {
        return Err(RuleError::Unreachable);
    }
    if !s.tile(to).walkable() || s.entity_at(to).is_some() {
        return Err(RuleError::Blocked);
    }
    let from = s.player().pos;
    if from == to {
        return Err(RuleError::Unreachable);
    }
    let best = reach(s, from, s.ap);
    let dims = s.dims;
    let Some((cost, _)) = best[dims.index(to)] else {
        return Err(RuleError::Unreachable);
    };
    if cost > s.ap {
        return Err(RuleError::NotEnoughAp);
    }
    let path = rebuild_path(s.dims, &best, from, to).ok_or(RuleError::Unreachable)?;

    s.get_mut(PLAYER).unwrap().pos = to;
    s.ap -= cost;
    out.push(Event::Moved { who: PLAYER, path });
    refresh_sight(s, out);
    out.push(Event::ApChanged { value: s.ap });
    Ok(())
}

fn player_attack(s: &mut State, target: Pos, out: &mut Vec<Event>) -> Result<(), RuleError> {
    if s.ap < ATTACK_AP {
        return Err(RuleError::NotEnoughAp);
    }
    let from = s.player().pos;
    if !from.adjacent(target) {
        return Err(RuleError::OutOfRange);
    }
    let Some(victim) = s
        .entity_at(target)
        .filter(|e| e.kind.is_enemy())
        .map(|e| e.id)
    else {
        return Err(RuleError::NoTarget);
    };

    s.ap -= ATTACK_AP;
    out.push(Event::AttackSwing {
        who: PLAYER,
        target: victim,
        at: target,
    });

    let crit = s.rng.chance(CRIT_PERCENT);
    let base = Kind::Player.damage();
    let dmg = if crit { base * 2 } else { base };
    deal_damage(s, victim, dmg, crit, out);
    out.push(Event::ApChanged { value: s.ap });
    Ok(())
}

fn player_cast(
    s: &mut State,
    spell: SpellId,
    target: Pos,
    out: &mut Vec<Event>,
) -> Result<(), RuleError> {
    if s.ap < spell.ap_cost() {
        return Err(RuleError::NotEnoughAp);
    }
    if s.ember < spell.ember_cost() {
        return Err(RuleError::NotEnoughEmber);
    }
    if s.cooldowns[spell.index()] > 0 {
        return Err(RuleError::OnCooldown);
    }
    let from = s.player().pos;

    match spell {
        SpellId::Firebolt => {
            let dir = from.dir_to(target).ok_or(RuleError::OutOfRange)?;
            if from.manhattan(target) > spell.range() {
                return Err(RuleError::OutOfRange);
            }
            let (area, hit) = bolt_path(s, from, dir, spell.range());
            if area.is_empty() {
                return Err(RuleError::Blocked);
            }
            let landing = *area.last().unwrap();
            pay(s, spell, out);
            out.push(Event::SpellCast {
                who: PLAYER,
                spell,
                from,
                to: landing,
                area: area.clone(),
            });
            if let Some(id) = hit {
                let crit = s.rng.chance(CRIT_PERCENT);
                let dmg = if crit { 6 } else { 3 };
                deal_damage(s, id, dmg, crit, out);
            }
        }
        SpellId::FrostNova => {
            let victims: Vec<EntityId> = s
                .entities
                .iter()
                .filter(|e| e.alive() && e.kind.is_enemy() && e.pos.adjacent(from))
                .map(|e| e.id)
                .collect();
            let area: Vec<Pos> = from.neighbors().filter(|p| s.tile(*p).walkable()).collect();
            pay(s, spell, out);
            out.push(Event::SpellCast {
                who: PLAYER,
                spell,
                from,
                to: from,
                area,
            });
            for id in victims {
                if let Some(e) = s.get_mut(id) {
                    e.slowed = true;
                    e.telegraph.clear();
                }
                deal_damage(s, id, 2, false, out);
            }
        }
        SpellId::Blink => {
            if !s.dims.contains(target) {
                return Err(RuleError::OutOfBounds);
            }
            if !s.is_visible(target) {
                return Err(RuleError::Unreachable);
            }
            if from.manhattan(target) > spell.range() {
                return Err(RuleError::OutOfRange);
            }
            if !s.free(target) {
                return Err(RuleError::Blocked);
            }
            pay(s, spell, out);
            out.push(Event::SpellCast {
                who: PLAYER,
                spell,
                from,
                to: target,
                area: vec![from, target],
            });
            s.get_mut(PLAYER).unwrap().pos = target;
            refresh_sight(s, out);
        }
    }

    out.push(Event::ApChanged { value: s.ap });
    Ok(())
}

fn pay(s: &mut State, spell: SpellId, out: &mut Vec<Event>) {
    s.ap -= spell.ap_cost();
    s.ember -= spell.ember_cost();
    s.cooldowns[spell.index()] = spell.cooldown();
    out.push(Event::EmberChanged {
        value: s.ember,
        delta: -(spell.ember_cost() as i32),
    });
}

// ---------------------------------------------------------------------------
// End of round and enemy phase
// ---------------------------------------------------------------------------

fn end_turn(s: &mut State, out: &mut Vec<Event>) {
    s.phase = Phase::Enemies;
    out.push(Event::PhaseChanged {
        phase: Phase::Enemies,
    });

    // Sleepers are skipped entirely: no pathfinding, no attack, no cost. On a
    // full dungeon this is the difference between a handful of path searches
    // per round and one for every creature on the map.
    let ids: Vec<EntityId> = s
        .entities
        .iter()
        .filter(|e| e.alive() && e.kind.is_enemy() && e.awake)
        .map(|e| e.id)
        .collect();

    for id in ids {
        if s.victory.is_some() {
            break;
        }
        if s.get(id).map(|e| !e.alive()).unwrap_or(true) {
            continue;
        }
        if s.get(id).map(|e| e.slowed).unwrap_or(false) {
            let at = s.get(id).unwrap().pos;
            s.get_mut(id).unwrap().slowed = false;
            out.push(Event::Blocked { who: id, at });
            continue;
        }
        match s.get(id).unwrap().kind {
            Kind::Warden => warden_turn(s, id, out),
            Kind::Wretch => wretch_turn(s, id, out),
            Kind::Player => {}
        }
        if !s.player().alive() {
            break;
        }
    }

    if check_game_over(s, out) {
        return;
    }
    start_turn(s, out);
}

fn step_toward(s: &mut State, id: EntityId, steps: u32, out: &mut Vec<Event>) {
    let from = s.get(id).unwrap().pos;
    let goal = s.player().pos;
    // Find the cheapest reachable tile adjacent to the player, then walk
    // `steps` tiles along that path.
    let best = reach(s, from, 64);
    let dims = s.dims;
    let mut target = None;
    let mut target_cost = u32::MAX;
    for p in goal.neighbors() {
        if let Some((c, _)) = best[dims.index(p)] {
            if c < target_cost {
                target_cost = c;
                target = Some(p);
            }
        }
    }
    let Some(target) = target else { return };
    let Some(path) = rebuild_path(s.dims, &best, from, target) else {
        return;
    };
    let take = (steps as usize + 1).min(path.len());
    let walked: Vec<Pos> = path[..take].to_vec();
    if walked.len() < 2 {
        return;
    }
    let dest = *walked.last().unwrap();
    s.get_mut(id).unwrap().pos = dest;
    out.push(Event::Moved {
        who: id,
        path: walked,
    });
}

fn melee(s: &mut State, id: EntityId, out: &mut Vec<Event>) -> bool {
    let pos = s.get(id).unwrap().pos;
    let ppos = s.player().pos;
    if !pos.adjacent(ppos) {
        return false;
    }
    let kind = s.get(id).unwrap().kind;
    out.push(Event::AttackSwing {
        who: id,
        target: PLAYER,
        at: ppos,
    });
    deal_damage(s, PLAYER, kind.damage(), false, out);
    true
}

fn wretch_turn(s: &mut State, id: EntityId, out: &mut Vec<Event>) {
    if melee(s, id, out) {
        return;
    }
    step_toward(s, id, 1, out);
    melee(s, id, out);
}

fn warden_turn(s: &mut State, id: EntityId, out: &mut Vec<Event>) {
    // 1. A lance announced last round goes off now.
    let pending = s.get(id).unwrap().telegraph.clone();
    if !pending.is_empty() {
        s.get_mut(id).unwrap().telegraph.clear();
        out.push(Event::LanceFired {
            who: id,
            area: pending.clone(),
        });
        let ppos = s.player().pos;
        if pending.contains(&ppos) {
            deal_damage(s, PLAYER, LANCE_DAMAGE, false, out);
        }
        maybe_spawn(s, id, out);
        return;
    }

    // 2. In melee range, it strikes.
    if melee(s, id, out) {
        maybe_spawn(s, id, out);
        return;
    }

    // 3. Aligned with the player: it announces a flame lance.
    let pos = s.get(id).unwrap().pos;
    let ppos = s.player().pos;
    if let Some(dir) = pos.dir_to(ppos) {
        let area = ray(s, pos, dir, s.dims.w.max(s.dims.h));
        if area.contains(&ppos) {
            s.get_mut(id).unwrap().telegraph = area.clone();
            out.push(Event::Telegraph { who: id, area });
            maybe_spawn(s, id, out);
            return;
        }
    }

    // 4. Otherwise it closes in.
    step_toward(s, id, 1, out);
    melee(s, id, out);
    maybe_spawn(s, id, out);
}

#[allow(clippy::manual_is_multiple_of)]
fn maybe_spawn(s: &mut State, boss: EntityId, out: &mut Vec<Event>) {
    let Some(b) = s.get(boss) else { return };
    if !b.alive() || b.hp * 2 > b.max_hp {
        return;
    }
    if s.turn % SPAWN_EVERY != 0 {
        return;
    }
    let origin = b.pos;
    let player = s.player().pos;
    let candidates: Vec<Pos> = s
        .dims
        .iter()
        .filter(|p| s.free(*p) && p.manhattan(origin) <= 3 && *p != player)
        .collect();
    if candidates.is_empty() {
        return;
    }
    let pick = candidates[s.rng.below(candidates.len() as u32) as usize];
    let id = s.next_id;
    s.next_id += 1;
    s.entities.push(Entity::new(id, Kind::Wretch, pick));
    out.push(Event::Spawned {
        who: id,
        kind: Kind::Wretch,
        at: pick,
    });
}

/// Nothing drains until the player commits to the boss room, and then the
/// pressure ramps from that moment.
fn decay_damage(turn: u32, arena_entered: Option<u32>) -> u32 {
    let Some(entered) = arena_entered else {
        return 0;
    };
    let inside = turn.saturating_sub(entered);
    if inside < DECAY_FROM {
        0
    } else {
        1 + (inside - DECAY_FROM) / DECAY_STEP
    }
}

fn start_turn(s: &mut State, out: &mut Vec<Event>) {
    s.turn += 1;
    s.phase = Phase::Player;
    s.ap = MAX_AP;

    let drain = decay_damage(s.turn, s.arena_entered);
    if drain > 0 {
        out.push(Event::EmbersDying { damage: drain });
        deal_damage(s, PLAYER, drain, false, out);
        if check_game_over(s, out) {
            return;
        }
    }

    for c in s.cooldowns.iter_mut() {
        *c = c.saturating_sub(1);
    }

    let mut gain = 1;
    if s.tile(s.player().pos) == Tile::Brazier {
        gain += 1;
    }
    let before = s.ember;
    s.ember = (s.ember + gain).min(MAX_EMBER);
    if s.ember != before {
        out.push(Event::EmberChanged {
            value: s.ember,
            delta: (s.ember - before) as i32,
        });
    }

    refresh_sight(s, out);

    out.push(Event::PhaseChanged {
        phase: Phase::Player,
    });
    out.push(Event::TurnStarted {
        turn: s.turn,
        ap: s.ap,
        ember: s.ember,
    });
}

// ---------------------------------------------------------------------------
// Interface helpers
// ---------------------------------------------------------------------------

/// Every legal action in the current state. Used to grey out buttons and
/// highlight tiles, so the UI never reimplements a rule.
pub fn legal_actions(state: &State) -> Vec<Action> {
    let mut out = Vec::new();
    if state.victory.is_some() || state.phase != Phase::Player {
        return out;
    }
    out.push(Action::EndTurn);
    let from = state.player().pos;

    // Reachable is not the same as legal any more: `player_move` refuses a tile
    // the player cannot see, so the filter has to be applied here too or the UI
    // would offer moves the engine rejects.
    for to in reachable_tiles(state, from, state.ap) {
        if state.is_visible(to) {
            out.push(Action::MoveTo { to });
        }
    }
    if state.ap >= ATTACK_AP {
        for p in from.neighbors() {
            if state.is_visible(p)
                && state
                    .entity_at(p)
                    .map(|e| e.kind.is_enemy())
                    .unwrap_or(false)
            {
                out.push(Action::Attack { target: p });
            }
        }
    }
    for spell in SpellId::ALL {
        if state.ap < spell.ap_cost()
            || state.ember < spell.ember_cost()
            || state.cooldowns[spell.index()] > 0
        {
            continue;
        }
        match spell {
            SpellId::Firebolt => {
                for dir in Dir::ALL {
                    for p in ray(state, from, dir, spell.range()) {
                        out.push(Action::Cast { spell, target: p });
                    }
                }
            }
            SpellId::FrostNova => out.push(Action::Cast {
                spell,
                target: from,
            }),
            SpellId::Blink => {
                for p in state.dims.iter() {
                    if from.manhattan(p) <= spell.range()
                        && state.free(p)
                        && state.is_visible(p)
                        && p != from
                    {
                        out.push(Action::Cast { spell, target: p });
                    }
                }
            }
        }
    }
    out
}

/// Replays a sequence of actions from a seed. This is the function a server
/// (Elixir through Rustler, or a Rust binary) uses to validate a score without
/// trusting the client.
pub fn replay(seed: u64, actions: &[Action]) -> Result<State, RuleError> {
    let mut s = crate::level::new_game(seed);
    for a in actions {
        let (next, _) = apply(&s, *a)?;
        s = next;
    }
    Ok(s)
}
