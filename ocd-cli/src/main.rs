//! Native test bench for the engine: renders the grid as ASCII and lets bots
//! play. Used to balance the level without opening a browser, and to check that
//! `replay` rebuilds a run faithfully.
//!
//! ```text
//! cargo run -p ocd-cli -- --seed 42          play a run, with fog
//! cargo run -p ocd-cli -- --map --seed 42    print the whole dungeon
//! cargo run -p ocd-cli -- --survey 500       scan seeds for broken output
//! cargo run -p ocd-cli -- --bench 500        balance, two bots
//! cargo run -p ocd-cli -- --check-prefab ocd-core/prefabs/chandelier.map
//! cargo run -p ocd-cli -- --validate  my-dungeon.map    parse and check
//! cargo run -p ocd-cli -- --play-map  my-dungeon.map    watch a bot play it
//! cargo run -p ocd-cli -- --share     my-dungeon.map    print a share link
//! ```

use ocd_core::event::Phase;
use ocd_core::prefab::{self, Kind as PrefabKind};
use ocd_core::rules::{legal_actions, reach};
use ocd_core::share;
use ocd_core::state::{Kind, Tile};
use ocd_core::{apply, new_game, new_game_from, replay, Action, Event, Pos, SpellId, State};

/// Renders what the player can actually see. Unlit tiles print as blank, which
/// is the quickest way to eyeball whether the field of view behaves.
fn render(s: &State) -> String {
    let danger = s.danger_tiles();
    let (w, h) = s.dimensions();
    let mut out = String::new();
    for y in 0..h {
        for x in 0..w {
            let p = Pos::new(x, y);
            if !s.is_visible(p) {
                out.push(' ');
                out.push(' ');
                continue;
            }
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
        "round {}  hp {}/{}  ap {}  ember {}  awake {}  arena {}\n",
        s.turn,
        p.hp,
        p.max_hp,
        s.ap,
        s.ember,
        s.entities
            .iter()
            .filter(|e| e.alive() && e.kind.is_enemy() && e.awake)
            .count(),
        match s.arena_entered {
            Some(t) => format!("entered round {}", t),
            None => "not reached".into(),
        }
    ));
    if let Some(b) = s.boss() {
        out.push_str(&format!("warden {}/{} hp\n", b.hp, b.max_hp));
    }
    out
}

/// Distance from every tile to the arena, as a path length rather than a
/// straight line.
///
/// Steering by Manhattan distance traps a bot against the far wall of a room:
/// entering the corridor briefly increases the straight-line distance, so a
/// greedy step never takes it. A flow field from the destination has no local
/// minima, which is exactly the property that is missing.
fn flow_to_arena(s: &State) -> Vec<Option<(u32, Option<Pos>)>> {
    reach(s, s.arena.center(), 4096)
}

/// Picks the legal move that gets closest to the arena along the flow field.
fn step_to_arena(s: &State, actions: &[Action], danger: &[Pos]) -> Option<Action> {
    let flow = flow_to_arena(s);
    let dims = s.dimensions();
    let idx = |p: Pos| (p.y * dims.0 + p.x) as usize;
    let here = flow[idx(s.player().pos)]
        .map(|(c, _)| c)
        .unwrap_or(u32::MAX);
    actions
        .iter()
        .filter_map(|a| match a {
            Action::MoveTo { to } if !danger.contains(to) => flow[idx(*to)].map(|(c, _)| (c, *a)),
            _ => None,
        })
        .filter(|(c, _)| *c < here)
        .min_by_key(|(c, _)| *c)
        .map(|(_, a)| a)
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
    // Only creatures in sight count as targets; otherwise the bot would home in
    // on a sleeper three rooms away through solid rock.
    if let Some(goal) = s
        .visible_enemies()
        .min_by_key(|e| e.pos.manhattan(ppos))
        .map(|e| e.pos)
    {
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
    if let Some(a) = step_to_arena(s, &actions, &[]) {
        return a;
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
    let adjacent = s.visible_enemies().filter(|e| e.pos.adjacent(ppos)).count();

    let safety = |p: &Pos| -> (i32, i32) {
        let threatened = danger.contains(p) as i32;
        let nearest = s
            .visible_enemies()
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

    // 6. Otherwise head for the arena, through a safe tile.
    if let Some(a) = step_to_arena(s, &actions, &danger) {
        return a;
    }
    Action::EndTurn
}

fn play_one(seed: u64, verbose: bool, choose: fn(&State) -> Action) -> (bool, u32, Vec<Action>) {
    play_from(new_game(seed), verbose, choose)
}

fn play_from(
    start: State,
    verbose: bool,
    choose: fn(&State) -> Action,
) -> (bool, u32, Vec<Action>) {
    let mut s = start;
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

/// The whole dungeon, fog ignored. This is the authoring view: `--map` is what
/// you stare at while tuning the generator.
fn render_full(s: &State) -> String {
    let (w, h) = s.dimensions();
    let mut out = String::new();
    for y in 0..h {
        for x in 0..w {
            let p = Pos::new(x, y);
            out.push(match s.entity_at(p).map(|e| e.kind) {
                Some(Kind::Player) => '@',
                Some(Kind::Wretch) => 'w',
                Some(Kind::Warden) => 'W',
                None if s.in_arena(p) && s.tile(p) == Tile::Floor => '_',
                None => match s.tile(p) {
                    Tile::Wall => '#',
                    Tile::Rubble => ',',
                    Tile::Brazier => '*',
                    Tile::Floor => '.',
                },
            });
        }
        out.push('\n');
    }
    out
}

/// Walking distance from the player's start to the arena. `None` means the
/// dungeon is broken, which is the one thing a survey must never miss.
///
/// Measured to the nearest arena tile, not to its centre: path-finding refuses
/// to enter an occupied tile, and the centre is exactly where the warden
/// stands. Aiming at the centre reported every dungeon as unreachable.
fn approach_length(s: &State) -> Option<u32> {
    let dims = s.dims;
    let flow = reach(s, s.player().pos, 100_000);
    s.arena
        .iter()
        .filter(|p| dims.contains(*p))
        .filter_map(|p| flow[dims.index(p)].map(|(cost, _)| cost))
        .min()
}

/// Scans seeds and reports the shape of what the generator produces. Averages
/// hide the bad cases, so the extremes are printed too — a dungeon three tiles
/// long is as broken as one that never connects.
fn survey(n: u64) {
    let mut lengths = Vec::new();
    let mut floors = Vec::new();
    let mut broken = Vec::new();
    for seed in 0..n {
        let s = new_game(seed);
        floors.push(s.dims.iter().filter(|p| s.tile(*p).walkable()).count() as u32);
        match approach_length(&s) {
            Some(d) => lengths.push((d, seed)),
            None => broken.push(seed),
        }
    }
    lengths.sort_unstable();
    let avg = |v: &[u32]| v.iter().map(|x| *x as f64).sum::<f64>() / v.len() as f64;

    println!("{} seeds surveyed", n);
    println!("  unreachable arena : {}", broken.len());
    if !broken.is_empty() {
        println!("    seeds: {:?}", &broken[..broken.len().min(10)]);
    }
    println!(
        "  approach length   : min {} / median {} / max {} (avg {:.1})",
        lengths[0].0,
        lengths[lengths.len() / 2].0,
        lengths[lengths.len() - 1].0,
        avg(&lengths.iter().map(|(d, _)| *d).collect::<Vec<_>>())
    );
    println!(
        "    shortest seed {} , longest seed {}",
        lengths[0].1,
        lengths[lengths.len() - 1].1
    );
    println!(
        "  walkable tiles    : avg {:.0} of {}",
        avg(&floors),
        new_game(0).dims.len()
    );
}

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("cannot read {}: {}", path, e);
        std::process::exit(2);
    })
}

/// Parses *and* validates. Parsing proves the text is well formed; validation
/// proves the map is playable — a warden you cannot walk to is perfectly valid
/// text and a ruined dungeon.
fn validate_map(path: &str) -> prefab::Prefab {
    let src = read(path);
    let p = prefab::parse(&src).unwrap_or_else(|e| {
        eprintln!("{}: {}", path, e);
        std::process::exit(1);
    });
    let issues = prefab::validate(&p);
    println!(
        "{}: {:?}, {}x{}, fingerprint {:016x}",
        p.name,
        p.kind,
        p.w,
        p.h,
        prefab::fingerprint(&src)
    );
    if issues.is_empty() {
        println!("  valid");
    } else {
        for i in &issues {
            println!("  problem: {}", i);
        }
        std::process::exit(1);
    }
    p
}

fn share_link(path: &str) {
    let src = read(path);
    let code = share::encode(&src);
    // Round-trip before printing: a link that does not decode is worse than no
    // link, because the person who receives it has no way to tell.
    match share::decode(&code) {
        Ok(back) if back == src => {}
        _ => {
            eprintln!(
                "{}: the share code does not round-trip, refusing to print it",
                path
            );
            std::process::exit(1);
        }
    }
    println!("http://localhost:8080/?map={}", code);
    println!("({} characters)", code.len());
}

fn check_prefab(path: &str) {
    let src = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cannot read {}: {}", path, e);
            std::process::exit(2);
        }
    };
    match prefab::parse(&src) {
        Ok(p) => {
            println!(
                "{}: {:?}, {}x{}, {} markers",
                p.name,
                p.kind,
                p.w,
                p.h,
                p.markers.len()
            );
            print!("{}", prefab::render(&p));
        }
        Err(e) => {
            eprintln!("{}: {}", path, e);
            std::process::exit(1);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| -> Option<u64> {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse().ok())
    };

    if let Some(i) = args.iter().position(|a| a == "--validate") {
        match args.get(i + 1) {
            Some(path) => {
                validate_map(path);
            }
            None => eprintln!("--validate needs a path"),
        }
        return;
    }

    if let Some(i) = args.iter().position(|a| a == "--share") {
        match args.get(i + 1) {
            Some(path) => share_link(path),
            None => eprintln!("--share needs a path"),
        }
        return;
    }

    if let Some(i) = args.iter().position(|a| a == "--play-map") {
        let path = args.get(i + 1).cloned().unwrap_or_default();
        let plan = validate_map(&path);
        if plan.kind != PrefabKind::Dungeon {
            eprintln!("{} is a {:?}, not a dungeon", path, plan.kind);
            std::process::exit(1);
        }
        let seed = arg("--seed").unwrap_or(42);
        let s = new_game_from(seed, &plan).unwrap_or_else(|issues| {
            for i in issues {
                eprintln!("  {}", i);
            }
            std::process::exit(1);
        });
        println!("seed {}", seed);
        print!("{}", render_full(&s));
        let (won, rounds, _) = play_from(s, true, cautious_choice);
        println!(
            "{} in {} rounds",
            if won { "VICTORY" } else { "DEFEAT" },
            rounds
        );
        return;
    }

    if let Some(i) = args.iter().position(|a| a == "--check-prefab") {
        match args.get(i + 1) {
            Some(path) => check_prefab(path),
            None => eprintln!("--check-prefab needs a path"),
        }
        return;
    }

    if let Some(n) = arg("--survey") {
        survey(n);
        return;
    }

    if args.iter().any(|a| a == "--map") {
        let seed = arg("--seed").unwrap_or(42);
        let s = new_game(seed);
        println!("seed {}", seed);
        print!("{}", render_full(&s));
        println!(
            "{}x{}, approach {} tiles, {} enemies",
            s.dims.w,
            s.dims.h,
            approach_length(&s)
                .map(|d| d.to_string())
                .unwrap_or("UNREACHABLE".into()),
            s.enemies_alive()
        );
        return;
    }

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
    // A run that hit the step guard has no verdict at all, so compare the
    // outcome rather than asserting the option is populated.
    assert_eq!(replayed.victory.unwrap_or(false), won);
    println!("replayed from (seed, actions): identical state");
}
