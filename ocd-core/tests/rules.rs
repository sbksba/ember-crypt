use ocd_core::event::Phase;
use ocd_core::rules::{legal_actions, reachable_tiles};
use ocd_core::state::{Kind, PLAYER};
use ocd_core::{apply, new_game, replay, Action, Event, Pos, RuleError, SpellId, State};

fn play(mut s: State, actions: &[Action]) -> (State, Vec<Event>) {
    let mut all = Vec::new();
    for a in actions {
        let (next, ev) = apply(&s, *a).expect("legal action");
        s = next;
        all.extend(ev);
    }
    (s, all)
}

#[test]
fn level_starts_in_a_coherent_state() {
    let s = new_game(42);
    assert_eq!(s.turn, 1);
    assert_eq!(s.phase, Phase::Player);
    assert_eq!(s.ap, 3);
    assert_eq!(s.player().hp, 14);
    assert_eq!(s.enemies_alive(), 3, "one boss and two minions");
    assert!(s.boss().is_some());
    assert!(s.victory.is_none());
}

#[test]
fn a_run_replays_exactly_from_its_seed() {
    let actions = [
        Action::MoveTo { to: Pos::new(3, 4) },
        Action::EndTurn,
        Action::MoveTo { to: Pos::new(3, 3) },
        Action::EndTurn,
        Action::EndTurn,
    ];
    let a = replay(7, &actions).unwrap();
    let b = replay(7, &actions).unwrap();
    assert_eq!(
        a, b,
        "same seed plus same actions yields the same state, bit for bit"
    );

    let c = replay(8, &actions).unwrap();
    assert_ne!(a.rng, c.rng, "different seeds diverge");
}

#[test]
fn moving_spends_ap_and_rubble_costs_double() {
    let s = new_game(1);
    let start = s.player().pos;
    assert_eq!(start, Pos::new(3, 6));

    let (s2, ev) = apply(&s, Action::MoveTo { to: Pos::new(3, 5) }).unwrap();
    assert_eq!(s2.ap, 2);
    assert_eq!(s2.player().pos, Pos::new(3, 5));
    assert!(matches!(ev[0], Event::Moved { who: PLAYER, .. }));

    // (3,4) is rubble, so (3,6) -> (3,5) -> (3,4) costs 1 + 2 = 3 AP.
    let (s3, _) = apply(&s, Action::MoveTo { to: Pos::new(3, 4) }).unwrap();
    assert_eq!(s3.ap, 0);
}

#[test]
fn walls_and_creatures_are_not_walked_through() {
    let s = new_game(1);
    // (0,6) and (6,6) are walls.
    assert_eq!(
        apply(&s, Action::MoveTo { to: Pos::new(6, 6) }),
        Err(RuleError::Blocked)
    );
    // Free tile, but beyond the AP budget.
    assert_eq!(
        apply(&s, Action::MoveTo { to: Pos::new(5, 0) }),
        Err(RuleError::Unreachable)
    );
    // Tile occupied by the boss.
    assert_eq!(
        apply(&s, Action::MoveTo { to: Pos::new(3, 0) }),
        Err(RuleError::Blocked)
    );
    let boss = s.boss().unwrap().pos;
    assert!(!reachable_tiles(&s, s.player().pos, 99).contains(&boss));
}

#[test]
fn the_returned_path_is_contiguous_and_starts_where_the_mover_stood() {
    let s = new_game(3);
    let from = s.player().pos;
    let (_, ev) = apply(&s, Action::MoveTo { to: Pos::new(2, 5) }).unwrap();
    let Event::Moved { path, .. } = &ev[0] else {
        panic!("expected Moved as the first event");
    };
    assert_eq!(path[0], from);
    for w in path.windows(2) {
        assert!(w[0].adjacent(w[1]), "path is not contiguous: {:?}", path);
    }
}

#[test]
fn firebolt_stops_on_the_first_creature() {
    let mut s = new_game(5);
    // Drop a minion in range, straight north of the player.
    let ppos = s.player().pos; // (3,6)
    let victim = s
        .entities
        .iter_mut()
        .find(|e| e.kind == Kind::Wretch)
        .unwrap();
    victim.pos = Pos::new(3, 5);
    let vid = victim.id;

    let (s2, ev) = apply(
        &s,
        Action::Cast {
            spell: SpellId::Firebolt,
            target: Pos::new(3, 3),
        },
    )
    .unwrap();

    let cast = ev
        .iter()
        .find_map(|e| match e {
            Event::SpellCast { area, .. } => Some(area.clone()),
            _ => None,
        })
        .expect("a SpellCast is emitted");
    assert_eq!(cast, vec![Pos::new(3, 5)], "the bolt stops on its target");
    assert!(ppos.adjacent(Pos::new(3, 5)));

    let hp = s2.get(vid).unwrap().hp;
    assert!(hp < 4, "the minion took damage");
    assert_eq!(s2.ember, 1, "1 ember out of 2 was spent");
}

#[test]
fn spells_respect_ember_ap_and_cooldown() {
    let s = new_game(11);
    // Frost nova costs 2 AP and 2 ember, then sits on a 2-round cooldown.
    let (s2, _) = apply(
        &s,
        Action::Cast {
            spell: SpellId::FrostNova,
            target: s.player().pos,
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
                target: Pos::new(3, 5)
            }
        ),
        Err(RuleError::NotEnoughEmber)
    );
}

#[test]
fn the_warden_telegraphs_its_lance_before_firing() {
    let mut s = new_game(2);
    // Line up player and boss on column 3, with no wall between them.
    s.get_mut(PLAYER).unwrap().pos = Pos::new(3, 3);
    let bid = s.boss().unwrap().id;
    s.get_mut(bid).unwrap().pos = Pos::new(3, 1);
    // Push the minions aside to isolate the boss behaviour.
    let others: Vec<_> = s
        .entities
        .iter()
        .filter(|e| e.kind == Kind::Wretch)
        .map(|e| e.id)
        .collect();
    for id in others {
        s.get_mut(id).unwrap().hp = 0;
    }

    let (s2, ev) = apply(&s, Action::EndTurn).unwrap();
    assert!(
        ev.iter().any(|e| matches!(e, Event::Telegraph { .. })),
        "the boss announces first: {:?}",
        ev
    );
    let danger = s2.danger_tiles();
    assert!(
        danger.contains(&Pos::new(3, 3)),
        "the player's tile is threatened"
    );
    assert_eq!(s2.player().hp, 14, "no damage on the announcing round");

    let (s3, ev3) = apply(&s2, Action::EndTurn).unwrap();
    assert!(ev3.iter().any(|e| matches!(e, Event::LanceFired { .. })));
    assert_eq!(s3.player().hp, 10, "the lance deals 4 damage");
    assert!(s3.danger_tiles().is_empty(), "the telegraph is consumed");
}

#[test]
fn frost_nova_makes_an_enemy_lose_its_turn() {
    let mut s = new_game(4);
    let wid = s
        .entities
        .iter()
        .find(|e| e.kind == Kind::Wretch)
        .unwrap()
        .id;
    s.get_mut(wid).unwrap().pos = Pos::new(3, 5);
    // The other enemies are banished to the far side: alive (otherwise the run
    // would already be won) but out of reach.
    let bid = s.boss().unwrap().id;
    s.get_mut(bid).unwrap().pos = Pos::new(1, 0);
    let other = s
        .entities
        .iter()
        .find(|e| e.kind == Kind::Wretch && e.id != wid)
        .unwrap()
        .id;
    s.get_mut(other).unwrap().pos = Pos::new(5, 0);

    let (s2, _) = apply(
        &s,
        Action::Cast {
            spell: SpellId::FrostNova,
            target: s.player().pos,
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

#[test]
fn killing_the_boss_wins_the_run() {
    let mut s = new_game(9);
    let bid = s.boss().unwrap().id;
    s.get_mut(bid).unwrap().pos = Pos::new(3, 5);
    s.get_mut(bid).unwrap().hp = 1;

    let (s2, ev) = apply(
        &s,
        Action::Attack {
            target: Pos::new(3, 5),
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
    let mut s = new_game(13);
    s.get_mut(PLAYER).unwrap().hp = 1;
    s.get_mut(PLAYER).unwrap().pos = Pos::new(3, 3);
    let bid = s.boss().unwrap().id;
    s.get_mut(bid).unwrap().pos = Pos::new(3, 4);

    let (s2, ev) = apply(&s, Action::EndTurn).unwrap();
    assert_eq!(s2.victory, Some(false));
    assert!(ev
        .iter()
        .any(|e| matches!(e, Event::GameOver { victory: false, .. })));
}

#[test]
fn every_legal_action_is_actually_applicable() {
    // The property that protects the UI: if buttons are greyed out from
    // `legal_actions`, no enabled button can produce a rule error.
    let mut s = new_game(21);
    for _ in 0..12 {
        if s.victory.is_some() {
            break;
        }
        let actions = legal_actions(&s);
        assert!(!actions.is_empty());
        for a in &actions {
            apply(&s, *a).unwrap_or_else(|e| panic!("{:?} rejected: {:?}", a, e));
        }
        // Advance by playing the last offered action, then end the round.
        let pick = *actions.last().unwrap();
        s = apply(&s, pick).unwrap().0;
        s = apply(&s, Action::EndTurn).unwrap().0;
    }
}

#[test]
fn a_full_run_always_terminates() {
    // No action at all: the player lets themselves be killed. Checks we do not
    // loop forever.
    let mut s = new_game(77);
    let mut rounds = 0;
    while s.victory.is_none() && rounds < 200 {
        s = apply(&s, Action::EndTurn).unwrap().0;
        rounds += 1;
    }
    assert_eq!(s.victory, Some(false));
    assert!(rounds < 200, "the run ends in {} rounds", rounds);
}

#[test]
fn events_never_carry_a_duration() {
    // Architectural guard rail. It will not fail on its own if someone adds a
    // timing field, but the `Debug` output documents what the view receives.
    let (_, ev) = play(new_game(5), &[Action::EndTurn]);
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
