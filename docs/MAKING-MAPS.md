# Making and sharing dungeons

Anyone can draw a dungeon for Ember Crypt and send it to a friend as a link.
No account, no upload, no server: a map *is* its link.

This guide takes about ten minutes.

---

## 1. Open the editor

```sh
make editor
```

Then open <http://localhost:8081/editor.html>. It starts on the shipped boss
room so you have something real to poke at.

You can also open `tools/editor.html` straight off disk — it is plain HTML with
no build step. Going through `make editor` only avoids the restrictions some
browsers put on clipboard and downloads for `file://` pages.

## 2. Draw

Pick a brush on the left and paint. Left button paints, right button erases back
to floor, number keys `1`–`8` switch brush.

| Glyph | Brush | Meaning |
|---|---|---|
| `#` | Wall | blocks movement, sight and the warden's lance |
| `.` | Floor | ordinary ground |
| `,` | Rubble | passable, but costs 2 action points to enter |
| `*` | Brazier | end a round on one and gain an extra ember |
| `@` | Player | where the run starts |
| `W` | Warden | the boss |
| `w` | Wretch | a minion |
| `+` | Door | where a corridor may attach |
| `=` | Arena | marks the boss room |

Two glyphs need explaining.

**`=` marks the arena.** The ember clock only starts once the player crosses
into it, so this is what separates exploring from fighting. Paint `=` over the
floor of your boss room; the arena becomes the bounding box of every `=` you
painted, so it always ends up rectangular even if you draw an odd shape.

**`+` is a door**, and only matters for rooms you want the *generator* to use.
A complete dungeon needs none.

The preview on the right shows your room in the game's isometric projection.
Use it — a layout that reads well from above can turn into a wall of pillars in
perspective.

## 3. Set the header

Name it, and set **kind** to `dungeon` for a complete hand-drawn map. The other
two kinds are for rooms the procedural generator stamps into its own dungeons:
`arena` for a boss room, `room` for an ordinary one.

The editor tells you underneath the text whether the map is valid, and why not
when it is not.

## 4. Check it properly

The editor catches the obvious mistakes. The engine catches the rest:

```sh
make validate MAP=my-dungeon.map
```

```
two-halls: Dungeon, 25x9, fingerprint 70c438d714e8a254
  valid
```

The check that matters is **reachability**. A map whose warden is walled off is
perfectly well-formed text and a ruined dungeon — you can wander the whole thing
and never find the fight. Nothing in the drawing shows you that; the validator
walks it for you.

Then watch a bot play it:

```sh
make play-map MAP=my-dungeon.map SEED=3
```

It prints the full map, then plays with fog, so you can see whether your layout
is navigable and whether the fight is survivable.

## 5. Share it

```sh
make share MAP=my-dungeon.map
```

```
http://localhost:8080/?map=bmFtZTogdHdvLWhhbGxzCmtpbmQ6IGR1bmdlb24KLS0t…
(358 characters)
```

That link *is* the map. Swap `localhost:8080` for wherever the game is hosted
and send it to anyone. They open it, the map loads, they play.

People can also paste the raw text into **Play a community map** in the start
menu, which is handy when a chat client mangles a long link.

## 6. Limits, and why they exist

| Limit | Why |
|---|---|
| 80 × 60 tiles | A shared map is untrusted input; without a ceiling a pasted header could ask for a grid of millions of tiles. |
| Exactly one `@` and one `W` | Two starts or two bosses have no defined meaning, and guessing would make runs unreproducible. |
| At least one `=` | Without an arena the ember clock never starts and the run cannot end. |
| The warden must be walkable-to | The one mistake you cannot see by looking. |
| Rows must all be the same width | The commonest authoring slip. Padding it silently would hand you a skewed room. |

## 7. Scores on community maps

A run on the generated dungeon is `(seed, actions)`: replay it and you get the
same result, bit for bit. On a community map it becomes
`(fingerprint, seed, actions)`.

The fingerprint is a hash of the map text, shown by `make validate`. It exists
so that a score earned on one map cannot be moved to another — widen a corridor
after the fact and the fingerprint changes, so the run no longer validates.

It guards against accidental mismatch and casual tampering, not against a
determined forger. If a public leaderboard ever ships, the server has to keep
the map text it accepted and replay against that.

---

## Worked example

`ocd-core/prefabs/example-dungeon.map`, shipped with the project:

```
name: two-halls
kind: dungeon
---
#########################
#.......#...............#
#..@....#...=========...#
#.......#...=..w....=...#
#.......+...=...W...=...#
#.......#...=.......=...#
#..w....#...=========...#
#.......#...............#
#########################
```

Two halls joined by a door. The player starts left with one wretch for company,
the arena fills the right hall, and the warden waits in the middle of it with a
guard. Small, but it exercises everything: exploration, an ambush on the way,
and a clock that only starts when you commit.

Open it in the editor, change something, and see what the validator says.

---

## Contributing a map back

Send a pull request adding your `.map` file to `ocd-core/prefabs/`. `make
prefabs` validates every file in that folder, so CI catches a broken map before
it reaches anybody.

Prefabs of kind `room` and `arena` get stamped into generated dungeons, so a
good room is reused forever rather than played once.

---

## For maintainers: keeping the editor honest

The editor re-implements validation and share-link encoding in JavaScript so it
can react while you draw. If that copy ever drifted from the engine, the editor
would export a dungeon the game then refuses — the worst outcome for someone who
just spent an hour on it.

`tools/xcheck/expected.tsv` is the contract, and both sides are held to it:

```sh
make xcheck                       # the editor, via Node
cargo test -p ocd-core --test xcheck   # the engine
```

Changing a validation rule or a message means changing it in `prefab.rs`, in
`editor.html` and in `expected.tsv` together. To add a case, append a block to
`vectors.txt` (blocks are separated by a line reading `@@@`) and a matching line
to `expected.tsv`.
