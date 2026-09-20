//! The demo's single level: "The Ember Crypt".
//!
//! One 7x7 room, two minions, one boss. The scenery is a character grid so it
//! stays readable and easy to tweak.

use crate::event::Phase;
use crate::geom::{Pos, H, W};
use crate::rng::Rng;
use crate::state::{Entity, Kind, State, Tile, MAX_AP, PLAYER};

/// `#` wall or pillar, `,` rubble (2 AP), `*` brazier, `.` floor.
const MAP: [&str; H as usize] = [
    "#...*.#", //
    "..#....", //
    ".,..#,.", //
    "*.....#", //
    ".#.,...", //
    "....#..", //
    "#.*...#", //
];

pub const PLAYER_START: Pos = Pos::new(3, 6);
pub const WARDEN_START: Pos = Pos::new(3, 0);
const WRETCH_STARTS: [Pos; 2] = [Pos::new(0, 2), Pos::new(5, 1)];

pub fn new_game(seed: u64) -> State {
    let mut tiles = Vec::with_capacity((W * H) as usize);
    for row in MAP.iter() {
        let chars: Vec<char> = row.chars().collect();
        assert_eq!(chars.len(), W as usize, "map row has the wrong width");
        for c in chars {
            tiles.push(match c {
                '#' => Tile::Wall,
                ',' => Tile::Rubble,
                '*' => Tile::Brazier,
                _ => Tile::Floor,
            });
        }
    }

    let mut entities = vec![Entity::new(PLAYER, Kind::Player, PLAYER_START)];
    let mut next_id = PLAYER + 1;
    entities.push(Entity::new(next_id, Kind::Warden, WARDEN_START));
    next_id += 1;
    for p in WRETCH_STARTS {
        entities.push(Entity::new(next_id, Kind::Wretch, p));
        next_id += 1;
    }

    State {
        seed,
        rng: Rng::from_seed(seed),
        turn: 1,
        phase: Phase::Player,
        ap: MAX_AP,
        ember: 2,
        cooldowns: [0; 3],
        tiles,
        entities,
        next_id,
        victory: None,
    }
}
