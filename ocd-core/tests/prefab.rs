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

    assert_eq!(p.markers_of(Marker::PlayerStart).next(), Some(Pos::new(3, 1)));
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
        Err(PrefabError::RaggedRow { row: 1, width: 3, expected: 4 })
    );
    assert_eq!(
        prefab::parse("name: x\nkind: room\n---\n#+#\n#?#\n"),
        Err(PrefabError::UnknownGlyph { row: 1, col: 1, glyph: '?' })
    );
    assert_eq!(
        prefab::parse("kind: room\n---\n#+#\n"),
        Err(PrefabError::MissingName)
    );
    assert_eq!(
        prefab::parse("name: x\nkind: cave\n---\n#+#\n"),
        Err(PrefabError::UnknownKind("cave".into()))
    );
    assert_eq!(prefab::parse("name: x\n#+#\n"), Err(PrefabError::MissingSeparator));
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
