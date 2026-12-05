# Ember Crypt

[![ci](https://github.com/sbksba/ember-crypt/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/sbksba/ember-crypt/actions/workflows/ci.yml)
[![licence: MIT](https://img.shields.io/badge/licence-MIT-8f1519)](LICENSE)
[![rust 1.87+](https://img.shields.io/badge/rust-1.87%2B-b7410e)](Cargo.toml)

**[Play it](https://sbksba.github.io/ember-crypt/play/)** ·
**[Draw a dungeon](https://sbksba.github.io/ember-crypt/editor/)** ·
[About the project](https://sbksba.github.io/ember-crypt/)

A turn-based dungeon crawler: a seeded dungeon, sleeping minions, and a boss
arena whose threshold starts a clock you cannot outrun. Rules engine in Rust,
web front-end through WebAssembly, animations driven by an event stream.

Hand-made dungeons travel as links — the map *is* the URL, with no account and
nothing uploaded anywhere. See [docs/MAKING-MAPS.md](docs/MAKING-MAPS.md).

Inspired in spirit by *One Card Dungeon* — the mechanics are rewritten, not
lifted. None of the original name, rules text or art is used.

The codebase is English. The game ships in English and French, chosen from a
start menu.

---

## Getting started

Everything runs through Podman; nothing to install on the host but Podman
itself. Building outside a container needs Rust 1.87 or newer — the floor is
declared as `rust-version` in the workspace manifest.

```sh
make            # list every target
make test       # engine tests
make serve      # compile the wasm and serve on http://localhost:8080
make lan        # same, and print the address phones on your network use
make bench N=500  # balance: two bots over 500 runs
make check      # fmt --check, clippy and tests, as CI would
```

Contributing is covered in [CONTRIBUTING.md](CONTRIBUTING.md), including the
three contracts the tests defend and what to run before opening a pull request.

If you prefer a local Rust toolchain (`rustup target add
wasm32-unknown-unknown` plus `wasm-pack`), force it with `RUST_LOCAL=1 make
serve`; the same fallback kicks in automatically when podman is missing, and the
files are then served through a small Python server with the right MIME type
for `.wasm`.

### Podman by hand

```sh
# Dev image (Rust + wasm32 target + wasm-pack)
podman build -f Containerfile.dev -t ember-crypt-dev .

# Tests and compilation, with the cargo cache kept in named volumes
podman run --rm -it -v "$PWD:/src:Z" \
  -v ember-cargo-registry:/usr/local/cargo/registry \
  -v ember-cargo-target:/src/target \
  -w /src ember-crypt-dev \
  wasm-pack build ocd-wasm --target web --out-dir ../web/pkg --release

# Delivery image (multi-stage: builds, then keeps only the static files)
podman build -f Containerfile -t ember-crypt .
podman run --rm -p 8080:8080 ember-crypt
```

The delivery image listens on **8080**, an unprivileged port, so it runs
rootless with no `--cap-add` and no special setup. The `:Z` on the mount is for
SELinux (Fedora, RHEL) and is harmless elsewhere.

---

## Letting other people test on their phones

```sh
make lan
```

It prints the address to open, a QR code to scan when `qrencode` is installed,
and the firewall command if the port looks closed. Anyone on the same network
then opens `http://<your-ip>:8080`.

Three things usually get in the way, in decreasing order of likelihood.

**The host firewall.** `podman run -p` already publishes on every interface, so
nothing is missing on the container side. On Fedora, firewalld drops the
incoming connection and phones simply hang:

```sh
sudo firewall-cmd --add-port=8080/tcp                  # until reboot
sudo firewall-cmd --add-port=8080/tcp --permanent && sudo firewall-cmd --reload
```

**Client isolation on the access point.** Many routers — and nearly every guest
network — stop devices from talking to each other. If the phone cannot reach the
laptop at all, try a personal hotspot from the phone with the laptop joining it,
which reverses the roles and sidesteps the setting.

**The wrong address.** `make lan` reads the interface carrying the default
route. On a machine with several networks, that may not be the one the phones
are on; `ip -4 addr` shows them all.

You do not need HTTPS. The game uses nothing that requires a secure context:
WebAssembly, canvas, the Web Animations API and `localStorage` all work over
plain HTTP on a private address. That also means no certificate warnings to talk
your testers through.

Phones cache aggressively, so after a rebuild ask them to pull down to refresh.
The nginx configuration already serves everything `no-cache`, which makes that
reliable rather than hopeful.

---

## Languages

`web/js/i18n.js` is the only file holding player-facing copy. It carries one
dictionary per language plus the picker shown in the start menu.

Adding a language means two edits in that single file: one entry in `LANGUAGES`
and one dictionary beside `en` and `fr`. Nothing else changes — static labels in
`index.html` carry `data-i18n` attributes and are filled at boot and on every
switch, and `t()` falls back to English for any key a dictionary has not
translated yet.

The chosen language is remembered in `localStorage`. On a first visit the
browser preference decides, and `?lang=fr` overrides everything, which is handy
for testing. A `?seed=` link skips the menu and drops straight into that run.

Language names in the picker are always written in their own language, so the
right one stays recognisable whatever is currently selected.

---

## How to play

You get 3 action points per round and up to 4 ember.

| Action | Cost | Effect |
|---|---|---|
| Move | 1 AP per tile (2 on rubble) | orthogonal, no diagonals |
| Strike | 2 AP | 3 damage in melee, 20% critical |
| Firebolt | 1 AP + 1 ember | straight line over 4 tiles, stops on the first target |
| Frost nova | 2 AP + 2 ember | 2 damage all around, target loses its turn |
| Blink | 1 AP + 1 ember | 3 tiles, walls ignored |

One ember per round, two if you end on a brazier. The warden alternates melee
and a flame lance: the lance is **announced one round ahead**, and the
threatened tiles flash red. From round 12 the crypt drains you, harder and
harder — that clock is what forces you to finish.

Press anywhere during an animation to skip it. `×1` cycles the speed. `Undo`
steps back.

---

## Authoring tools

The dungeon is generated from the seed, but the boss room is drawn by hand. Both
have tooling.

```sh
make map SEED=42     # print a whole generated dungeon, fog ignored
make survey N=500    # scan seeds for unreachable or stunted dungeons
make prefabs         # validate every file in ocd-core/prefabs
make editor          # paint rooms at http://localhost:8081/editor.html
```

### Prefabs

A prefab is a room drawn as text — the same grid `make map` prints:

```
name: chandelier
kind: arena
---
#####+#####
#*.......*#
#....w....#
#..#...#..#
#....W....#
#..#.,.#..#
#....w....#
#*.......*#
#####+#####
```

`#` wall, `.` floor, `,` rubble, `*` brazier, `@` player start, `W` warden,
`w` wretch, `+` a door where a corridor may attach. Marker glyphs leave floor
behind them, so nothing ever starts inside rock.

Doors are the reason the format exists. The generator joins corridors to a door
rather than wherever geometry lands them, so a carefully drawn wall never gets
punched through.

Files live in `ocd-core/prefabs/` and are embedded at build time. Editing
`chandelier.map` changes the boss room without touching Rust. A malformed prefab
fails loudly rather than generating a silently broken dungeon, and `make
prefabs` catches it before it gets that far.

### The editor

`tools/editor.html` is plain HTML with no build step. It paints on a grid,
previews in the game's isometric projection, and round-trips the text format —
paste a prefab in, edit, copy it back out. Its validation mirrors
`prefab.rs`, so it will not let you export a file the engine would reject.

### Community maps

A hand-drawn dungeon is a prefab of kind `dungeon`, played as-is with no
generation. It travels as a single link — `?map=<code>` — so the game accepts
contributions with no backend at all, and the start menu takes pasted text for
when a chat client mangles a long URL.

```sh
make validate MAP=my-dungeon.map   # parse, then check it is actually playable
make play-map MAP=my-dungeon.map   # watch a bot walk it
make share    MAP=my-dungeon.map   # print the link
```

A run on a community map is `(fingerprint, seed, actions)` rather than
`(seed, actions)`: the fingerprint pins the score to that exact map text.

`docs/MAKING-MAPS.md` is the full walkthrough for contributors.

### Surveying the generator

`make survey` is the guard against a bad tuning pass. It reports how many seeds
produce an unreachable arena (it should always be zero — connectivity is
structural) and the spread of approach lengths, because an average hides the bad
cases: a dungeon three tiles long is as broken as one that never connects.

---

## The published site

`https://sbksba.github.io/ember-crypt/` is built and deployed by the `ci`
workflow on every push to `main`. It carries the landing page, the game at
`/play/` and the editor at `/editor/`.

```sh
make site         # build _site exactly as the workflow does
make serve-site   # and serve it on :8082, from a subpath
```

The preview deliberately mounts the build under `/ember-crypt/` instead of `/`,
because Pages publishes a project site under a path: an absolute URL that only
works at a domain root then fails locally rather than after deploying.

Two things the workflow checks that are easy to get wrong and silent when you
do. `_site/.nojekyll` stops Pages running the tree through Jekyll, which drops
files whose names begin with an underscore — wasm-pack emits some. And after
deploying, a smoke job fetches the three entry points and asserts the `.wasm`
comes back as `application/wasm`; a browser refuses to stream-instantiate it
otherwise, and the landing page looks perfectly fine right up until someone
presses play.

Enabling this on a fresh fork takes one setting: **Settings → Pages → Source →
GitHub Actions**. Without it the deploy job fails with a permissions error.

---

## Architecture

Three layers, separated by two contracts.

```
ocd-core   pure rules, no I/O and no clock
   |       apply(&State, Action) -> Result<(State, Vec<Event>), RuleError>
   v
ocd-wasm   translation only, no gameplay decisions
   |
   v
web/js     Director: the only place that talks in milliseconds
```

### Contract 1 — a run fits in `(seed, actions)`

The PRNG is part of the state. Two identical `State` values produce exactly the
same stream, so `rules::replay(seed, &actions)` rebuilds the state bit for bit.
You get, for free:

- **undo** — `Game::undo()` replays the truncated log, with no undo stack to
  maintain;
- **replay** — a run stores in a few dozen bytes;
- **server-side validation** — a score is only accepted if it replays, without
  duplicating a single line of logic.

### Contract 2 — the core narrates, the view stages

`apply` returns not just the new state but the list of what just happened:
`Moved { path }`, `SpellCast { area }`, `Damaged { crit }`, `Telegraph`,
`LanceFired`, and so on.

None of those events carries a duration. Animating from a *diff* between two
states does not work: you learn that a creature moved, not which way it went,
nor whether it was knocked back or teleported. The path is in the event, so the
on-screen trajectory is exactly the one the engine computed. A test fails if a
timing field appears in `Event`.

On the view side, `Director` keeps a queue, locks input while it plays, and
always settles back on the engine's final state — even when skipped. The display
therefore cannot drift away from the game.

### Contract 3 — the interface does not know the rules

`Game::hints()` returns the reachable tiles, the threatened tiles and the list
of legal actions. Buttons grey themselves out from that list, and a test checks
that every action `legal_actions` returns is genuinely applicable. If a button
is enabled, the action goes through.

### Rendering

No `rotateX`/`rotateZ` on the container: that would flatten sprites and
projectiles into the ground plane too. Coordinates are projected instead
(`web/js/iso.js`), and whatever should stand upright does.

- **DOM** for what must stay clickable and readable: tiles, sprites, HUD. Walls
  are the same tiles, extruded by a single `clip-path` that collapses exactly
  onto the diamond when the height is zero.

The camera tilt is one number, `TILT` in `iso.js` — tile height over tile width.
0.50 is classic 2:1 isometry, 1.00 looks straight down. `WALL_H` is derived from
it, because tall walls on a shallow projection read as towers. `main.js` pushes
both into CSS custom properties at boot, so the stylesheet never repeats the
geometry.

Append `?tilt=0.62` to the URL to try a value against the real board without
rebuilding. Anything outside 0.40 to 1.00 is ignored.
- **Canvas** overlaid for the effects: hundreds of DOM particles will not hold
  60 fps on a phone.

Both layers read the same projection function, so a spark always lands on the
tile it aims at.

---

## Balance

`ocd-cli` pits two bots against the level and doubles as a test bench:

```sh
make bench N=500
```

Current tuning — warden 24 hp, player 14 hp, strike at 2 AP for 3 damage, drain
from round 12:

| Bot | Wins | Average length |
|---|---|---|
| greedy (charges, never retreats) | ~27% | ~7 rounds |
| cautious (stalls, dodges) | low | ~16 rounds, dies to the drain |

Both lose, for opposite reasons: charging costs too much, stalling lets the
clock win. An attentive human should sit between the two. Adding the drain is
what made the level playable — without it you could dodge forever on a 7x7 grid
without ever closing the fight; 171 rounds were observed before the fix.

---

## Adding Elixir

Right now the game is entirely client-side: there is nothing to run on a server.
Elixir becomes relevant the day you want a daily seed, a leaderboard, saved runs
or asynchronous play between players.

The important part: **do not reimplement the rules in Elixir.** Reuse
`ocd-core` through a Rustler NIF and you keep one implementation for two
runtimes. That is the real argument for this Rust/Elixir pairing.

```rust
// native/ocd_nif/src/lib.rs
#[rustler::nif(schedule = "DirtyCpu")]
fn verify(seed: u64, actions: Vec<ActionTerm>) -> Result<Summary, Error> {
    let actions: Vec<Action> = actions.into_iter().map(Into::into).collect();
    let state = ocd_core::replay(seed, &actions)?;
    Ok(Summary { victory: state.victory, turns: state.turn })
}
```

```elixir
# The server stores only the seed and the log: a few dozen bytes per run, and an
# invalid score cannot get through the door.
def submit(seed, actions) do
  case OcdNif.verify(seed, actions) do
    {:ok, %{victory: true, turns: t}} -> Leaderboard.record(seed, t, actions)
    _ -> {:error, :invalid_run}
  end
end
```

Phoenix Channels is the right transport. LiveView fits less well here: the game
state is local and highly interactive, and a server round trip per click would
kill the animations.

---

## Troubleshooting

**`wasm-opt` fails on "Bulk memory operations require bulk memory"**

Since Rust 1.87 the `wasm32-unknown-unknown` target emits bulk-memory operations
and non-trapping float-to-int conversions by default, while the `wasm-opt`
bundled with wasm-pack validates against an older feature set. The `--enable-*`
flags in the `[package.metadata.wasm-pack.profile.release]` block of
`ocd-wasm/Cargo.toml` fix it. As a last resort, `wasm-opt = false`: the module
stays functional, it is just about 15% larger.

Worth knowing: when this error fires, compilation itself has already succeeded
and `web/pkg/` holds a usable module.

**The browser keeps the old bundle after a rebuild**

Should not happen any more: `web/nginx.conf` serves everything `no-cache`
(ETag revalidation, 304 while nothing changed). No filename carries a content
hash — `ocd_wasm_bg.wasm` and `main.js` keep the same path across versions — so
a long cache would silently serve the previous version.

To check what the server actually sends:

```sh
curl -i http://127.0.0.1:8080/js/main.js | head -5
```

Use `127.0.0.1` rather than `localhost`: under rootless podman, `localhost` can
resolve to `::1` while the container only listens on IPv4, and `curl -s` would
hide the connection error. In the browser, Ctrl-Shift-R forces a reload past the
cache; a private window is the cleanest test.

**Cargo rebuilds nothing after an edit ("Finished in 0.03s")**

The `ember-cargo-target` volume is shared across invocations and cargo compares
modification times. An extracted archive restores old mtimes. The `wasm` target
touches the sources before building; by hand, `find . -name '*.rs' -exec touch
{} +` does the same. `make clean-volumes` wipes the caches outright.

**`make check` fails on `cargo fmt -- --check`**

Run `make fmt` and commit the result. Formatting uses rustfmt defaults, with no
`rustfmt.toml`, so a format-on-save editor stays in step on its own.

`make check` is the gate to wire into a hook or a CI job: it runs
`fmt --check`, clippy with `-D warnings`, and the test suite.

**Compilation fails on `no method named is_multiple_of`**

Your toolchain predates 1.87. Use the container (`make test` without
`RUST_LOCAL`) or update rustup.

**The board stays on the loading screen**

`web/pkg/` is missing or incomplete: run `make wasm` again. The browser
console names the module that failed to import. The delivery image also checks
every asset at build time and fails with `MISSING FILE: …` rather than serving
silent 404s.

---

## Project status

`make check` is the single command that says whether the tree is healthy:
formatting, clippy under `-D warnings`, and the tests. CI runs the same targets.

Verified:

- 31 tests pass — deterministic replay, movement costs, ranges and lines of
  sight, symmetric field of view, boss telegraph, the arena clock, applicability
  of every legal action, the prefab format and its round trip, and connectivity
  of 200 generated dungeons;
- clippy is clean under `-D warnings`, and `cargo fmt --check` passes;
- the editor agrees with the engine on 16 shared vectors, both sides held to the
  same contract file;
- `ocd-cli` plays full runs and revalidates every log through `replay`;
- the landing page renders without console errors or horizontal overflow at
  1280px and at 390px, and the site serves correctly from a repository subpath.

Not verified here:

- the game itself has not been rendered since the dungeon work — the wasm
  toolchain was unavailable in the environment these last changes were written
  in, so `web/pkg` could not be built. The first `make serve` after pulling is
  the real test;
- the published site has never been deployed; the workflow's smoke job is what
  will say whether Pages serves the `.wasm` with the right type.

Next steps: Johnn Four's five-room structure as a template of *roles* rather
than rectangles, locked doors and levers so a room can pose a puzzle instead of
a fight, and a daily-seed mode — which is where Elixir earns its keep.

---

## Licence

MIT, see `LICENSE`. The Rust ecosystem usually dual-licenses MIT or Apache-2.0;
if you want that here, add `LICENSE-APACHE` with the official Apache-2.0 text
and set `license = "MIT OR Apache-2.0"` back in the workspace manifest.
