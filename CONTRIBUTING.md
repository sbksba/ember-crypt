# Contributing

Two things worth knowing before you start, and then the usual.

## You need Podman, and nothing else

```sh
make            # list every target
make check      # fmt, clippy with -D warnings, the test suite
make serve      # build the wasm and play on :8080
```

The first run builds a development image carrying Rust, the wasm32 target and
wasm-pack, so none of that has to exist on your machine. Cargo caches live in
named volumes, so later runs are fast.

If you would rather use your own toolchain, `RUST_LOCAL=1` in front of any
target switches to it — that is also what CI does. You then need Rust 1.87 or
newer (`rust-version` in the workspace manifest says why), the wasm32 target and
wasm-pack.

## Three contracts the tests defend

These are not style preferences. Each one is load-bearing, and breaking one
breaks several features at once that look unrelated.

**A run is `(seed, Vec<Action>)`.** The PRNG is part of the state, so replaying
the same actions rebuilds the same run bit for bit. Undo, replay and
server-side score validation all fall out of that. Anything that reads the
clock, the environment or a random source outside `State::rng` breaks it.

**Events carry no duration.** `apply` returns the new state *and* a list of what
happened. The renderer decides timing; the core never mentions milliseconds. A
test fails if a timing word appears in the `Event` enum's `Debug` output.

**The interface does not know the rules.** The UI asks `legal_actions` and greys
out the rest, so an enabled button can never produce a rule error. If you add an
action, add it there too — a test applies every action the function returns.

## Where things live

| Path | What it is |
|---|---|
| `ocd-core/` | the rules engine: no I/O, no clock, no rendering |
| `ocd-cli/` | native test bench — ASCII play, balance bench, generator survey |
| `ocd-wasm/` | the browser boundary; it translates and decides nothing |
| `web/` | the game: DOM for tiles and HUD, canvas overlay for effects |
| `tools/editor.html` | the prefab editor |
| `site/` | the landing page and the script that assembles the published site |
| `ocd-core/prefabs/` | hand-drawn rooms, embedded at build time |

## Changing the rules

Run the bench. Balance here is measured, not guessed:

```sh
make bench N=500     # two reference bots, win rate and run length
make survey N=500    # the generator: unreachable arenas, approach lengths
```

Both bots should lose, for opposite reasons — one charges and dies, the other
stalls until the clock kills it. If a change makes either comfortably win, the
change moved the difficulty even when it looked cosmetic. Put the before and
after numbers in the pull request.

## Changing prefabs or the editor

The editor re-implements validation and share-link encoding in JavaScript so it
can react while you draw. If that copy drifts from the engine, the editor
exports dungeons the game then refuses — the worst outcome for someone who just
spent an hour drawing one.

`tools/xcheck/expected.tsv` is the contract, and neither side is the reference:

```sh
make xcheck                            # the editor, under a DOM stub
cargo test -p ocd-core --test xcheck   # the engine
```

Changing a rule or a message means changing `prefab.rs`, `editor.html` and
`expected.tsv` together. To add a case, append a block to `vectors.txt` (blocks
are separated by a line reading `@@@`) and a matching line to `expected.tsv`.

## Changing the site

```sh
make serve-site     # builds _site and serves it from a subpath, like Pages does
```

The preview deliberately mounts the build under `/ember-crypt/` rather than at
`/`, because Pages publishes a project site under a path. An absolute URL that
only works at a domain root fails in the preview instead of after deploying.

## Commits

Conventional Commits (`feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `build:`,
`chore:`). Write the body for someone reading it in a year: what the change
makes possible or prevents, not a paraphrase of the diff. If you discovered
something the hard way, that sentence is the most valuable part of the message.

Formatting-only commits go in alone and get added to `.git-blame-ignore-revs`.
Turn it on once with:

```sh
git config blame.ignoreRevsFile .git-blame-ignore-revs
```
