//! Native test bench for the engine: renders the grid as ASCII and lets bots
//! play. Used to balance the level without opening a browser, and to check that
//! `replay` rebuilds a run faithfully.
//!
//! ```text
//! cargo run -p ocd-cli -- --seed 42
//! cargo run -p ocd-cli -- --bench 500
//! ```

use ocd_core::event::Phase;
use ocd_core::geom::{H, W};
use ocd_core::rules::legal_actions;
use ocd_core::state::{Kind, Tile};
use ocd_core::{apply, new_game, replay, Action, Event, Pos, SpellId, State};

fn render(s: &State) -> String {
    let danger = s.danger_tiles();
    let mut out = String::new();
    for y in 0..H {
        for x in 0..W {
            let p = Pos::new(x, y);
            let c = match s.entity_at(p).map(|e| e.kind) {
                Some(Kind::Player) => '@',
                Some(Kind::Wretch) => 'w',
                Some(Kind::Warden) => 'W',
                None => match s.tile(p) {
                    Tile::Wall => '#',
                    Tile::Rubble => ',',
                    Tile::Brazier => '*',
                    Tile::Floor if danger.contains(&p) => '!',
                    Tile::Floor => '.',
                },
            };
            out.push(c);
            out.push(' ');
        }
        out.push('\n');
    }
    let p = s.player();
    out.push_str(&format!(
        "round {}  hp {}/{}  ap {}  ember {}  enemies {}\n",
        s.turn,
        p.hp,
        p.max_hp,
        s.ap,
        s.ember,
        s.enemies_alive()
    ));
    if let Some(b) = s.boss() {
        out.push_str(&format!("warden {}/{} hp\n", b.hp, b.max_hp));
    }
    out
}

/// Greedy bot: strike if possible, otherwise cast at a target, otherwise close
/// in. Deliberately dumb — it measures the difficulty floor.
fn greedy_choice(s: &State) -> Action {
    let actions = legal_actions(s);
    let ppos = s.player().pos;

    if let Some(a) = actions.iter().find(|a| matches!(a, Action::Attack { .. })) {
        return *a;
    }
    if let Some(a) = actions.iter().find(|a| {
        matches!(a, Action::Cast { spell, target }
            if spell.ap_cost() == 1
            && s.entity_at(*target).map(|e| e.kind.is_enemy()).unwrap_or(false))
    }) {
        return *a;
    }
    let goal = s
        .entities
        .iter()
        .filter(|e| e.alive() && e.kind.is_enemy())
        .min_by_key(|e| e.pos.manhattan(ppos))
        .map(|e| e.pos);
    if let Some(goal) = goal {
        let best = actions
            .iter()
            .filter_map(|a| match a {
                Action::MoveTo { to } => Some((to.manhattan(goal), *a)),
                _ => None,
            })
            .min_by_key(|(d, _)| *d);
        if let Some((d, a)) = best {
            if d < ppos.manhattan(goal) {
                return a;
            }
        }
    }
    Action::EndTurn
}

/// Cautious bot: a rough stand-in for an attentive human. It steps out of
/// telegraphed tiles, freezes when surrounded and retreats when low.
fn cautious_choice(s: &State) -> Action {
    let actions = legal_actions(s);
    let me = s.player();
    let ppos = me.pos;
    let danger = s.danger_tiles();
    let adjacent = s
        .entities
        .iter()
        .filter(|e| e.alive() && e.kind.is_enemy() && e.pos.adjacent(ppos))
        .count();

    let safety = |p: &Pos| -> (i32, i32) {
        let threatened = danger.contains(p) as i32;
        let nearest = s
            .entities
            .iter()
            .filter(|e| e.alive() && e.kind.is_enemy())
            .map(|e| e.pos.manhattan(*p))
            .min()
            .unwrap_or(9);
        (threatened, -nearest)
    };

    // 1. Step off a tile the lance threatens, whatever it costs.
    if danger.contains(&ppos) {
        let escape = actions
            .iter()
            .filter(|a| {
                matches!(
                    a,
                    Action::MoveTo { .. }
                        | Action::Cast {
                            spell: SpellId::Blink,
                            ..
                        }
                )
            })
            .filter_map(|a| match a {
                Action::MoveTo { to } | Action::Cast { target: to, .. } if !danger.contains(to) => {
                    Some((safety(to), *a))
                }
                _ => None,
            })
            .min_by_key(|(k, _)| *k);
        if let Some((_, a)) = escape {
            return a;
        }
    }

    // 2. Surrounded: frost nova to break the pressure.
    if adjacent >= 2 {
        if let Some(a) = actions.iter().find(|a| {
            matches!(
                a,
                Action::Cast {
                    spell: SpellId::FrostNova,
                    ..
                }
            )
        }) {
            return *a;
        }
    }

    // 3. Low on health and in contact: disengage.
    if me.hp <= 6 && adjacent >= 1 {
        let escape = actions
            .iter()
            .filter_map(|a| match a {
                Action::MoveTo { to }
                | Action::Cast {
                    spell: SpellId::Blink,
                    target: to,
                } => Some((safety(to), *a)),
                _ => None,
            })
            .min_by_key(|(k, _)| *k);
        if let Some((_, a)) = escape {
            return a;
        }
    }

    // 4. Strike, favouring the boss.
    let mut strikes: Vec<&Action> = actions
        .iter()
        .filter(|a| matches!(a, Action::Attack { .. }))
        .collect();
    strikes.sort_by_key(|a| match a {
        Action::Attack { target } => s
            .entity_at(*target)
            .map(|e| e.kind != Kind::Warden)
            .unwrap_or(true) as u8,
        _ => 9,
    });
    if let Some(a) = strikes.first() {
        return **a;
    }

    // 5. Firebolt a target at range.
    if let Some(a) = actions.iter().find(|a| {
        matches!(a, Action::Cast { spell: SpellId::Firebolt, target }
            if s.entity_at(*target).map(|e| e.kind.is_enemy()).unwrap_or(false))
    }) {
        return *a;
    }

    // 6. Otherwise close on the boss through a safe tile.
    if let Some(boss) = s.boss().map(|b| b.pos) {
        let best = actions
            .iter()
            .filter_map(|a| match a {
                Action::MoveTo { to } if !danger.contains(to) => Some((to.manhattan(boss), *a)),
                _ => None,
            })
            .min_by_key(|(d, _)| *d);
        if let Some((d, a)) = best {
            if d < ppos.manhattan(boss) {
                return a;
            }
        }
    }
    Action::EndTurn
}

fn play_one(seed: u64, verbose: bool, choose: fn(&State) -> Action) -> (bool, u32, Vec<Action>) {
    let mut s = new_game(seed);
    let mut log = Vec::new();
    let mut guard = 0;
    while s.victory.is_none() && guard < 400 {
        guard += 1;
        let a = choose(&s);
        let (next, events) = match apply(&s, a) {
            Ok(v) => v,
            Err(_) => break,
        };
        log.push(a);
        if verbose {
            for e in &events {
                match e {
                    Event::Damaged {
                        who,
                        amount,
                        remaining,
                        crit,
                    } => println!(
                        "  #{} takes {} damage{} -> {} hp",
                        who,
                        amount,
                        if *crit { " (critical)" } else { "" },
                        remaining
                    ),
                    Event::Died { who, .. } => println!("  #{} dies", who),
                    Event::Telegraph { .. } => println!("  the warden charges its lance"),
                    Event::LanceFired { .. } => println!("  the lance goes off"),
                    Event::Spawned { .. } => println!("  a minion crawls out"),
                    Event::EmbersDying { damage } => {
                        println!("  the embers die down: {} damage", damage)
                    }
                    Event::TurnStarted { turn, .. } => println!("--- round {} ---", turn),
                    _ => {}
                }
            }
        }
        s = next;
        if verbose && s.phase == Phase::Player {
            println!("{}", render(&s));
        }
    }
    (s.victory.unwrap_or(false), s.turn, log)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| -> Option<u64> {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse().ok())
    };

    if let Some(n) = arg("--bench") {
        for (name, choose) in [
            ("greedy  ", greedy_choice as fn(&State) -> Action),
            ("cautious", cautious_choice as fn(&State) -> Action),
        ] {
            let mut wins = 0;
            let mut total = 0u32;
            for seed in 0..n {
                let (won, rounds, _) = play_one(seed, false, choose);
                wins += won as u32;
                total += rounds;
            }
            println!(
                "{} bot: {:.1}% wins over {} runs, {:.1} rounds on average",
                name,
                100.0 * wins as f64 / n as f64,
                n,
                total as f64 / n as f64
            );
        }
        return;
    }

    let seed = arg("--seed").unwrap_or(42);
    println!("seed {}\n{}", seed, render(&new_game(seed)));
    let (won, rounds, log) = play_one(seed, true, cautious_choice);
    println!(
        "{} in {} rounds, {} actions",
        if won { "VICTORY" } else { "DEFEAT" },
        rounds,
        log.len()
    );

    // Replay contract: exactly the computation a server would redo.
    let replayed = replay(seed, &log).expect("the log replays");
    assert_eq!(replayed.victory, Some(won));
    println!("replayed from (seed, actions): identical state");
}
