use ocd_core::event::Phase;
use ocd_core::fov;
use ocd_core::rng::Rng;
use ocd_core::rules::{legal_actions, reachable_tiles};
use ocd_core::state::{Entity, Kind, ATTACK_AP, MAX_AP, PLAYER, SIGHT};
use ocd_core::{
    apply, new_game, replay, Action, Dims, Event, Pos, Rect, RuleError, SpellId, State, Tile,
};
use std::collections::HashSet;

// ---------------------------------------------------------------------------
// A hand-built room.
//
// Rule tests used to run on the hand-drawn 7x7 map and hard-coded its
// coordinates. The dungeon is generated now, so those tests would be asserting
// against whatever the generator happened to produce. This gives them a fixed,
// fully lit 9x9 room instead: the rules under test have nothing to do with
// dungeon layout, and the tests say what they mean again.
// ---------------------------------------------------------------------------

const ROOM: i32 = 9;

fn room(seed: u64) -> State {
    let dims = Dims::new(ROOM, ROOM);
    let mut tiles = vec![Tile::Floor; dims.len()];
    for p in dims.iter() {
        if p.x == 0 || p.y == 0 || p.x == ROOM - 1 || p.y == ROOM - 1 {
            tiles[dims.index(p)] = Tile::Wall;
        }
    }
    let mut s = State {
        seed,
        rng: Rng::from_seed(seed),
        dims,
        turn: 1,
        phase: Phase::Player,
        ap: MAX_AP,
        ember: 2,
        cooldowns: [0; 3],
        tiles,
        visible: vec![true; dims.len()],
        entities: Vec::new(),
        next_id: 0,
        // Placed off to one side so the clock is not running during rule tests.
        arena: Rect::new(ROOM - 2, ROOM - 2, 1, 1),
        arena_entered: None,
        victory: None,
    };
    s.entities
        .push(Entity::new(PLAYER, Kind::Player, Pos::new(4, 6)));
    s.next_id = 1;
    // A dormant warden in the far corner. Without one, `check_game_over` sees
    // no boss alive and declares victory on the very first action — which is
    // correct behaviour, and makes a boss-less test room useless.
    spawn_asleep(&mut s, Kind::Warden, Pos::new(1, 1));
    s
}

fn spawn_asleep(s: &mut State, kind: Kind, at: Pos) -> u32 {
    let id = s.next_id;
    s.next_id += 1;
    s.entities.push(Entity::new(id, kind, at));
    id
}

/// Moves the room's warden into place and wakes it.
fn warden_at(s: &mut State, at: Pos) -> u32 {
    let id = s
        .entities
        .iter()
        .find(|e| e.kind == Kind::Warden)
        .expect("the room always has a warden")
        .id;
    let e = s.get_mut(id).unwrap();
    e.pos = at;
    e.awake = true;
    id
}

/// Adds an enemy that has already noticed the player.
fn spawn(s: &mut State, kind: Kind, at: Pos) -> u32 {
    let id = s.next_id;
    s.next_id += 1;
    let mut e = Entity::new(id, kind, at);
    e.awake = true;
    s.entities.push(e);
    id
}

fn player(s: &State) -> Pos {
    s.player().pos
}

// ---------------------------------------------------------------------------
// Movement
// ---------------------------------------------------------------------------

#[test]
fn moving_spends_ap_and_rubble_costs_double() {
    let mut s = room(1);
    s.set_tile(Pos::new(4, 4), Tile::Rubble);

    let (s2, ev) = apply(&s, Action::MoveTo { to: Pos::new(4, 5) }).unwrap();
    assert_eq!(s2.ap, 2);
    assert_eq!(player(&s2), Pos::new(4, 5));
    assert!(matches!(ev[0], Event::Moved { who: PLAYER, .. }));

    // (4,4) is rubble, so (4,6) -> (4,5) -> (4,4) costs 1 + 2 = 3 AP.
    let (s3, _) = apply(&s, Action::MoveTo { to: Pos::new(4, 4) }).unwrap();
    assert_eq!(s3.ap, 0);
}

#[test]
fn walls_and_creatures_are_not_walked_through() {
    let mut s = room(1);
    assert_eq!(
        apply(&s, Action::MoveTo { to: Pos::new(0, 6) }),
        Err(RuleError::Blocked),
        "the border is solid"
    );
    assert_eq!(
        apply(&s, Action::MoveTo { to: Pos::new(1, 4) }),
        Err(RuleError::Unreachable),
        "five tiles away, three action points"
    );
    let blocker = Pos::new(4, 5);
    spawn(&mut s, Kind::Wretch, blocker);
    assert_eq!(
        apply(&s, Action::MoveTo { to: blocker }),
        Err(RuleError::Blocked)
    );
    assert!(!reachable_tiles(&s, player(&s), 99).contains(&blocker));
}

#[test]
fn the_returned_path_is_contiguous_and_starts_where_the_mover_stood() {
    let s = room(3);
    let from = player(&s);
    let (_, ev) = apply(&s, Action::MoveTo { to: Pos::new(3, 5) }).unwrap();
    let Event::Moved { path, .. } = &ev[0] else {
        panic!("expected Moved as the first event");
    };
    assert_eq!(path[0], from);
    for w in path.windows(2) {
        assert!(w[0].adjacent(w[1]), "path is not contiguous: {:?}", path);
    }
}

// ---------------------------------------------------------------------------
// Spells
// ---------------------------------------------------------------------------

#[test]
fn firebolt_stops_on_the_first_creature() {
    let mut s = room(5);
    let vid = spawn(&mut s, Kind::Wretch, Pos::new(4, 5));

    let (s2, ev) = apply(
        &s,
        Action::Cast {
            spell: SpellId::Firebolt,
            target: Pos::new(4, 3),
        },
    )
    .unwrap();

    let area = ev
        .iter()
        .find_map(|e| match e {
            Event::SpellCast { area, .. } => Some(area.clone()),
            _ => None,
        })
        .expect("a SpellCast is emitted");
    assert_eq!(area, vec![Pos::new(4, 5)], "the bolt stops on its target");
    assert!(s2.get(vid).unwrap().hp < Kind::Wretch.max_hp());
    assert_eq!(s2.ember, 1, "1 ember out of 2 was spent");
}

#[test]
fn spells_respect_ember_ap_and_cooldown() {
    let s = room(11);
    let (s2, _) = apply(
        &s,
        Action::Cast {
            spell: SpellId::FrostNova,
            target: player(&s),
        },
    )
    .unwrap();
    assert_eq!(s2.ember, 0);
    assert_eq!(s2.ap, 1);
    assert_eq!(
        apply(
            &s2,
            Action::Cast {
                spell: SpellId::Firebolt,
                target: Pos::new(4, 5)
            }
        ),
        Err(RuleError::NotEnoughEmber)
    );
}

#[test]
fn frost_nova_makes_an_enemy_lose_its_turn() {
    let mut s = room(4);
    let wid = spawn(&mut s, Kind::Wretch, Pos::new(4, 5));

    let (s2, _) = apply(
        &s,
        Action::Cast {
            spell: SpellId::FrostNova,
            target: player(&s),
        },
    )
    .unwrap();
    assert!(s2.get(wid).unwrap().slowed);

    let hp_before = s2.player().hp;
    let (s3, ev) = apply(&s2, Action::EndTurn).unwrap();
    assert!(ev.iter().any(|e| matches!(e, Event::Blocked { .. })));
    assert_eq!(
        s3.player().hp,
        hp_before,
        "the frozen minion did not strike"
    );
    assert!(
        !s3.get(wid).unwrap().slowed,
        "the freeze lasts one round only"
    );
}

// ---------------------------------------------------------------------------
// The warden
// ---------------------------------------------------------------------------

#[test]
fn the_warden_telegraphs_its_lance_before_firing() {
    let mut s = room(2);
    s.get_mut(PLAYER).unwrap().pos = Pos::new(4, 6);
    warden_at(&mut s, Pos::new(4, 2));

    let (s2, ev) = apply(&s, Action::EndTurn).unwrap();
    assert!(
        ev.iter().any(|e| matches!(e, Event::Telegraph { .. })),
        "the warden announces first: {:?}",
        ev
    );
    assert!(s2.danger_tiles().contains(&Pos::new(4, 6)));
    assert_eq!(s2.player().hp, Kind::Player.max_hp(), "no damage yet");

    let (s3, ev3) = apply(&s2, Action::EndTurn).unwrap();
    assert!(ev3.iter().any(|e| matches!(e, Event::LanceFired { .. })));
    assert_eq!(
        s3.player().hp,
        Kind::Player.max_hp() - 4,
        "the lance deals 4"
    );
    assert!(s3.danger_tiles().is_empty(), "the telegraph is consumed");
}

#[test]
fn killing_the_boss_wins_the_run() {
    let mut s = room(9);
    let bid = warden_at(&mut s, Pos::new(4, 5));
    s.get_mut(bid).unwrap().hp = 1;

    let (s2, ev) = apply(
        &s,
        Action::Attack {
            target: Pos::new(4, 5),
        },
    )
    .unwrap();
    assert_eq!(s2.victory, Some(true));
    assert_eq!(s2.phase, Phase::Over);
    assert!(ev
        .iter()
        .any(|e| matches!(e, Event::GameOver { victory: true, .. })));
    assert_eq!(apply(&s2, Action::EndTurn), Err(RuleError::GameOver));
}

#[test]
fn dropping_to_zero_hp_loses_the_run() {
    let mut s = room(13);
    s.get_mut(PLAYER).unwrap().hp = 1;
    warden_at(&mut s, Pos::new(4, 5));

    let (s2, ev) = apply(&s, Action::EndTurn).unwrap();
    assert_eq!(s2.victory, Some(false));
    assert!(ev
        .iter()
        .any(|e| matches!(e, Event::GameOver { victory: false, .. })));
}

#[test]
fn attacking_costs_two_action_points() {
    let mut s = room(17);
    spawn(&mut s, Kind::Wretch, Pos::new(4, 5));
    let (s2, _) = apply(
        &s,
        Action::Attack {
            target: Pos::new(4, 5),
        },
    )
    .unwrap();
    assert_eq!(s2.ap, MAX_AP - ATTACK_AP);
}

// ---------------------------------------------------------------------------
// Contracts
// ---------------------------------------------------------------------------

#[test]
fn every_legal_action_is_actually_applicable() {
    // The property that protects the UI: if buttons are greyed out from
    // `legal_actions`, no enabled button can produce a rule error. Sight makes
    // this sharper than it looks — a reachable tile in the dark is not legal.
    for seed in [3u64, 21, 44] {
        let mut s = new_game(seed);
        for _ in 0..25 {
            if s.victory.is_some() {
                break;
            }
            let actions = legal_actions(&s);
            assert!(!actions.is_empty());
            for a in &actions {
                apply(&s, *a)
                    .unwrap_or_else(|e| panic!("seed {}: {:?} rejected: {:?}", seed, a, e));
            }
            let pick = *actions.last().unwrap();
            s = apply(&s, pick).unwrap().0;
            s = apply(&s, Action::EndTurn).unwrap().0;
        }
    }
}

#[test]
fn a_run_replays_exactly_from_its_seed() {
    // Play deterministically by always taking the last legal action, so the log
    // is generated rather than hand-written against a map we no longer control.
    let mut s = new_game(7);
    let mut log = Vec::new();
    for _ in 0..30 {
        if s.victory.is_some() {
            break;
        }
        let a = *legal_actions(&s).last().unwrap();
        log.push(a);
        s = apply(&s, a).unwrap().0;
    }

    let a = replay(7, &log).unwrap();
    let b = replay(7, &log).unwrap();
    assert_eq!(a, b, "same seed plus same actions, same state bit for bit");
    assert_eq!(a.player().pos, s.player().pos);
    assert_ne!(new_game(8).tiles, new_game(7).tiles, "seeds diverge");
}

#[test]
fn a_full_run_always_terminates() {
    // Standing in the arena doing nothing must kill you: that is the clock's
    // whole job. Outside it, idling is free by design.
    let mut s = new_game(77);
    s.get_mut(PLAYER).unwrap().pos = s.arena.center();
    let mut rounds = 0;
    while s.victory.is_none() && rounds < 200 {
        s = apply(&s, Action::EndTurn).unwrap().0;
        rounds += 1;
    }
    assert_eq!(s.victory, Some(false));
    assert!(
        rounds < 60,
        "the arena resolves quickly ({} rounds)",
        rounds
    );
}

#[test]
fn events_never_carry_a_duration() {
    let (_, ev) = apply(&room(5), Action::EndTurn).unwrap();
    assert!(!ev.is_empty());
    let rendered = format!("{:?}", ev);
    for forbidden in ["ms", "duration", "seconds", "delay"] {
        assert!(
            !rendered.to_lowercase().contains(forbidden),
            "the core must not talk about time: {}",
            forbidden
        );
    }
}

// ---------------------------------------------------------------------------
// Dungeon generation, sight and dormancy
// ---------------------------------------------------------------------------

/// Every tile reachable on foot from `from`, ignoring creatures and sight.
fn flood(s: &State, from: Pos) -> HashSet<Pos> {
    let mut seen = HashSet::new();
    let mut queue = vec![from];
    seen.insert(from);
    while let Some(p) = queue.pop() {
        for n in p.neighbors() {
            if s.dims.contains(n) && s.tile(n).walkable() && seen.insert(n) {
                queue.push(n);
            }
        }
    }
    seen
}

#[test]
fn every_generated_dungeon_is_connected_and_winnable_in_principle() {
    // The property a hand-drawn map once broke: a wall pattern split the board
    // in two and the boss became unreachable, which showed up only as a
    // baffling 0% win rate. Generation joins each room to the previous one, so
    // this holds by construction — the test guards the construction.
    for seed in 0..200u64 {
        let s = new_game(seed);
        let start = player(&s);
        let reachable = flood(&s, start);

        assert!(
            s.tile(start).walkable(),
            "seed {}: start inside a wall",
            seed
        );
        assert!(
            !s.in_arena(start),
            "seed {}: player starts in the arena",
            seed
        );

        let boss = s
            .boss()
            .unwrap_or_else(|| panic!("seed {}: no warden", seed));
        assert!(
            s.in_arena(boss.pos),
            "seed {}: warden outside the arena",
            seed
        );
        assert!(
            reachable.contains(&boss.pos),
            "seed {}: warden unreachable from the start",
            seed
        );

        for e in s.entities.iter().filter(|e| e.alive()) {
            assert!(
                s.tile(e.pos).walkable(),
                "seed {}: {:?} inside a wall",
                seed,
                e.kind
            );
        }
        let occupied: HashSet<Pos> = s.entities.iter().map(|e| e.pos).collect();
        assert_eq!(
            occupied.len(),
            s.entities.len(),
            "seed {}: stacked creatures",
            seed
        );
    }
}

#[test]
fn sight_is_symmetric() {
    // An asymmetric field of view produces the worst bug in this genre: a
    // creature that shoots you from a tile you cannot see it on.
    for seed in 0..25u64 {
        let s = new_game(seed);
        let a = player(&s);
        let from_a = fov::compute(&s, a, SIGHT);
        for b in s.dims.iter() {
            if !s.tile(b).walkable() || a.chebyshev(b) > SIGHT {
                continue;
            }
            let from_b = fov::compute(&s, b, SIGHT);
            assert_eq!(
                from_a[s.dims.index(b)],
                from_b[s.dims.index(a)],
                "seed {}: sight between {:?} and {:?} is one-way",
                seed,
                a,
                b
            );
        }
    }
}

#[test]
fn the_player_starts_in_the_dark_and_sleepers_stay_put() {
    let s = new_game(3);
    assert!(s.is_visible(player(&s)), "you can always see your own tile");

    let lit = s.dims.iter().filter(|p| s.is_visible(*p)).count();
    assert!(lit > 4, "something is lit");
    assert!(
        lit < s.dims.len() / 3,
        "most of the dungeon starts hidden ({} of {} lit)",
        lit,
        s.dims.len()
    );

    let dormant = s
        .entities
        .iter()
        .filter(|e| e.kind.is_enemy() && !e.awake)
        .count();
    assert_eq!(dormant, s.enemies_alive(), "every enemy starts dormant");

    let before: Vec<Pos> = s.entities.iter().map(|e| e.pos).collect();
    let (s2, _) = apply(&s, Action::EndTurn).unwrap();
    let after: Vec<Pos> = s2.entities.iter().map(|e| e.pos).collect();
    assert_eq!(before, after, "dormant creatures do not act");
}

#[test]
fn the_clock_only_starts_inside_the_arena() {
    let mut s = new_game(11);
    for _ in 0..20 {
        s = apply(&s, Action::EndTurn).unwrap().0;
    }
    assert_eq!(s.player().hp, s.player().max_hp, "exploring is free");
    assert!(s.arena_entered.is_none());

    s.get_mut(PLAYER).unwrap().pos = s.arena.center();
    let (s2, ev) = apply(&s, Action::EndTurn).unwrap();
    assert!(
        ev.iter().any(|e| matches!(e, Event::ArenaEntered { .. })),
        "crossing in is announced: {:?}",
        ev
    );
    assert!(s2.arena_entered.is_some());
    assert!(
        s2.entities
            .iter()
            .filter(|e| e.alive() && e.kind.is_enemy() && s2.in_arena(e.pos))
            .all(|e| e.awake),
        "the whole boss room rouses at once"
    );
}

#[test]
fn you_cannot_walk_into_the_dark() {
    let s = new_game(5);
    let unlit = s
        .dims
        .iter()
        .find(|p| s.tile(*p).walkable() && !s.is_visible(*p))
        .expect("some walkable tile is unlit");
    assert_eq!(
        apply(&s, Action::MoveTo { to: unlit }),
        Err(RuleError::Unreachable)
    );
    assert!(
        !legal_actions(&s)
            .iter()
            .any(|a| matches!(a, Action::MoveTo { to } if *to == unlit)),
        "and it is not offered either"
    );
}
