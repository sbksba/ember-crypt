use ocd_core::geom::Pos;
use ocd_core::prefab::{self, Kind, Marker, PrefabError};
use ocd_core::state::Tile;

const GOOD: &str = "name: cell\nkind: room\n---\n##+##\n#*.@#\n#.,W#\n#####\n";

#[test]
fn a_prefab_parses_into_tiles_and_markers() {
    let p = prefab::parse(GOOD).unwrap();
    assert_eq!(p.name, "cell");
    assert_eq!(p.kind, Kind::Room);
    assert_eq!((p.w, p.h), (5, 4));

    assert_eq!(p.tile(Pos::new(0, 0)), Tile::Wall);
    assert_eq!(p.tile(Pos::new(1, 1)), Tile::Brazier);
    assert_eq!(p.tile(Pos::new(2, 2)), Tile::Rubble);
    // A marker glyph leaves floor behind it, so creatures never start in rock.
    assert_eq!(p.tile(Pos::new(3, 1)), Tile::Floor);
    assert_eq!(p.tile(Pos::new(2, 0)), Tile::Floor);

    assert_eq!(
        p.markers_of(Marker::PlayerStart).next(),
        Some(Pos::new(3, 1))
    );
    assert_eq!(p.markers_of(Marker::Warden).next(), Some(Pos::new(3, 2)));
    assert_eq!(p.doors().collect::<Vec<_>>(), vec![Pos::new(2, 0)]);
}

#[test]
fn a_prefab_survives_a_round_trip() {
    // This is what lets the editor open a map, save it, and change nothing.
    let once = prefab::parse(GOOD).unwrap();
    let text = prefab::render(&once);
    let twice = prefab::parse(&text).unwrap();
    assert_eq!(once, twice);
    assert_eq!(text, prefab::render(&twice));
}

#[test]
fn authoring_mistakes_are_rejected_rather_than_patched_up() {
    // A ragged row is the commonest slip, and the one that would silently
    // produce a skewed room if the grid were padded instead.
    assert_eq!(
        prefab::parse("name: x\nkind: room\n---\n##+#\n###\n"),
        Err(PrefabError::RaggedRow {
            row: 1,
            width: 3,
            expected: 4
        })
    );
    assert_eq!(
        prefab::parse("name: x\nkind: room\n---\n#+#\n#?#\n"),
        Err(PrefabError::UnknownGlyph {
            row: 1,
            col: 1,
            glyph: '?'
        })
    );
    assert_eq!(
        prefab::parse("kind: room\n---\n#+#\n"),
        Err(PrefabError::MissingName)
    );
    assert_eq!(
        prefab::parse("name: x\nkind: cave\n---\n#+#\n"),
        Err(PrefabError::UnknownKind("cave".into()))
    );
    assert_eq!(
        prefab::parse("name: x\n#+#\n"),
        Err(PrefabError::MissingSeparator)
    );
    // A room with no door can never be joined to anything.
    assert_eq!(
        prefab::parse("name: x\nkind: room\n---\n###\n#.#\n###\n"),
        Err(PrefabError::NoDoor)
    );
}

#[test]
fn the_shipped_arena_is_valid_and_playable() {
    let src = include_str!("../prefabs/chandelier.map");
    let p = prefab::parse(src).unwrap_or_else(|e| panic!("chandelier.map: {e}"));
    assert_eq!(p.kind, Kind::Arena);
    assert_eq!(
        p.markers_of(Marker::Warden).count(),
        1,
        "an arena holds exactly one warden"
    );
    assert!(p.doors().count() >= 1, "and at least one way in");
    // Every door must sit on the outer wall, or the corridor would start inside.
    for d in p.doors() {
        assert!(
            d.x == 0 || d.y == 0 || d.x == p.w - 1 || d.y == p.h - 1,
            "door {:?} is not on the edge",
            d
        );
    }
}

// ---------------------------------------------------------------------------
// Community maps: validation, sharing, playing
// ---------------------------------------------------------------------------

use ocd_core::prefab::Issue;
use ocd_core::{new_game_from, share};

const DUNGEON: &str = include_str!("../prefabs/example-dungeon.map");

#[test]
fn the_example_dungeon_validates_and_plays() {
    let p = prefab::parse(DUNGEON).unwrap();
    assert_eq!(p.kind, Kind::Dungeon);
    assert!(
        prefab::validate(&p).is_empty(),
        "{:?}",
        prefab::validate(&p)
    );

    let s = new_game_from(7, &p).expect("a validated dungeon builds");
    assert_eq!(s.dimensions(), (p.w, p.h));
    assert!(s.boss().is_some());
    assert!(
        !s.in_arena(s.player().pos),
        "the player starts outside the arena"
    );
    assert!(s.is_visible(s.player().pos));
}

#[test]
fn a_dungeon_whose_warden_is_walled_off_is_rejected() {
    // The one failure a map author cannot see by looking: the text is perfectly
    // well formed, and the boss is simply unreachable.
    let sealed = "name: sealed\nkind: dungeon\n---\n\
                  #########\n\
                  #@......#\n\
                  #########\n\
                  #==W==..#\n\
                  #########\n";
    let p = prefab::parse(sealed).unwrap();
    assert!(prefab::validate(&p).contains(&Issue::WardenUnreachable));
    assert!(new_game_from(1, &p).is_err());
}

#[test]
fn dungeons_need_exactly_one_start_one_warden_and_an_arena() {
    let missing = "name: bare\nkind: dungeon\n---\n#####\n#...#\n#####\n";
    let p = prefab::parse(missing).unwrap();
    let issues = prefab::validate(&p);
    assert!(issues.contains(&Issue::NoPlayerStart));
    assert!(issues.contains(&Issue::WardenCount(0)));
    assert!(issues.contains(&Issue::NoArena));
}

#[test]
fn oversized_maps_are_refused_at_parse_time() {
    // A shared map is untrusted input; without a ceiling a pasted header could
    // ask for a grid of millions of tiles.
    let row = "#".repeat((prefab::MAX_W + 1) as usize);
    let src = format!("name: huge\nkind: dungeon\n---\n{row}\n");
    assert!(matches!(
        prefab::parse(&src),
        Err(prefab::PrefabError::TooLarge { .. })
    ));
}

#[test]
fn a_share_code_round_trips() {
    for src in [
        DUNGEON,
        "name: x\nkind: room\n---\n#+#\n#.#\n###\n",
        "a",
        "ab",
        "abc",
    ] {
        let code = share::encode(src);
        assert!(
            !code.contains('+') && !code.contains('/') && !code.contains('='),
            "share codes must survive a query string unescaped"
        );
        assert_eq!(share::decode(&code).unwrap(), src);
    }
}

#[test]
fn a_mangled_share_code_fails_instead_of_producing_rubbish() {
    let code = share::encode(DUNGEON);
    assert!(share::decode(&format!("{code}!")).is_err());
    // Chat clients wrap long links, so whitespace has to survive the trip.
    let wrapped = format!("{}\n{}", &code[..40], &code[40..]);
    assert_eq!(share::decode(&wrapped).unwrap(), DUNGEON);
}

#[test]
fn the_fingerprint_identifies_a_map_but_ignores_line_endings() {
    let a = prefab::fingerprint(DUNGEON);
    assert_eq!(a, prefab::fingerprint(&DUNGEON.replace('\n', "\r\n")));
    // One widened corridor is a different map, and a score earned on one must
    // not validate against the other.
    let tampered = DUNGEON.replacen('#', ".", 1);
    assert_ne!(a, prefab::fingerprint(&tampered));
}
