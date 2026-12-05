# mitra-factory

A Mitra model in, code built from scratch out. The model is in
`src/*.mitra`, beside the Rust: start at `src/factory.mitra`.

A run is cycles of three fresh coding sessions, each knowing only its
brief, the git history and the folder:

- **Intuition** reads the state, may review in the model's store
  (`evidence.mitra`) what it checked itself, and says `VERDICT: done` or
  `VERDICT: go on` with a `FOCUS:`.
- **Search** works on that focus: the code, its tests, and the model.
- **Compress** makes the code and the model simpler.

After every session the factory itself builds, runs the tests
(`cargo test`), asks Mitra (`mitra explain`) and commits. Nothing a session
does is undone: the session is trusted; its environment is checked before
the first one (`Machine::probe`), and Claude Code runs with none of the
user's own setup (`--safe-mode --strict-mcp-config`).

The run is **done** when Intuition says so and, on what is committed,
every test passes and Mitra explains everything it judges. It also stops
when the budget is spent, when cycles change nothing, or when the harness
or git fails. The report gives the verdicts, the input and output models,
their diff, the promises the output no longer states, and a line per
session.

## Run

```sh
cargo build --release -p mitra-cli -p mitra-factory
cp crates/mitra-factory/factory.example.toml factory.toml   # fill it in
target/release/mitra-factory --settings factory.toml --model DIR --entry model.mitra \
    --at REV --output factory/try [--ask "Build it in Rust."]
```

## Toys

`toys/` holds small models to watch the factory on: `counter` (the
baseline), `thermostat` (an environment to fake, a require, a quantified
claim), `flawed` (a model no code can satisfy).

## Tests

`cargo test -p mitra-factory` runs the factory end to end on
`toys/counter` with the script harness (real git, cargo and mitra; the
sessions scripted). `-- --ignored` runs real Claude Code on it.

## In a cloud session

Claude Code is installed and logged in there: nothing to set up.
`cargo build --release -p mitra-cli -p mitra-factory`, then
`cargo test --release -p mitra-factory -- --ignored --nocapture` builds
`toys/counter` with real Claude Code (2026-12-05: Done in 4 cycles,
71k tokens, 3 minutes). Leave `caffeinate` aside: it is macOS's, and
skipped where it is missing.

