# Factory

A software factory fed by a Mitra model. Agents from a registry, one per
kind of turn (implement, review, fix, refactor, test), each on a coding
harness (Claude Code, opencode, or a fake so tests need no inference),
work in steps; the tests and Mitra decide whether another step is needed.

In: a model, a git revision, an output branch, and whether to build from
scratch or from the diff. Out: a branch of commits from that revision
(the request's state, then one commit per turn kept), and a report: how
the run stopped, Mitra's tally, the tests, the old, requested and output
models, the remarks of a diff, the agents' reasoning, the factory's log
and the reviews.

The model: start at `src/factory.mitra`. Choices still open are marked
CHOICE TO CONFIRM (Fn).

## What keeps a run honest

- The goal is judged on the **requested** model. An agent allowed to
  change the model only proposes a change (in the report); weakening the
  model never meets the goal.
- A contradiction anywhere (a claim, the code, a row) blocks the goal,
  even under an ensure a passing test holds up.
- A turn that leaves fewer tests running, all passing, is thrown away.
- A turn that changes anything but the build's files and the model's
  files (`.mitra`, `mitra.toml`) is thrown away.
- A build from scratch clears the build's sources only (for Rust:
  `Cargo.toml`, `Cargo.lock`, `build.rs`, `src/`, `tests/`, `benches/`,
  `examples/`); the README, ignore rules and CI stay.
- The output branch is force-pushed only under `factory/`. Any other name
  must not exist in the repository yet; checked before the first turn.
- The work folder must be a clone of the repository set; another one is
  refused, never reused.
- No turn starts once the turns, tokens or time are spent: a budget is
  passed by one turn at most.

## Build, run, test

    cargo build --release -p mitra-cli          # at the repository's root: the mitra the tests use
    cd examples/factory
    cargo test --release                        # 40 tests; 19 end to end on real git repositories, fake harness
    cargo test --release -- --ignored claude_code --nocapture   # one real run with Claude Code (spends inference)
    mitra check src/factory.mitra
    mitra explain src/factory.mitra --code src --code tests

    cp factory.example.toml factory.toml        # set repository and folder
    cargo run --release --bin factory -- --settings factory.toml \
        --model path/to/model --entry src/model.mitra --at <revision> \
        --output factory/out --mode scratch [--build-root R] [--model-root R]

## Harnesses

**Claude Code** (`harness = "claude"`): `claude -p`, the brief on its
input, once per turn, on whatever `claude` is logged in with (your Claude
subscription, or an API key; the factory holds no key). Each turn is shut
in: `--restricted --strict-mcp-config --no-session-persistence`, and
`--permission-mode dontAsk` with the agent's tools allowed and every other
denied. The Mitra tool alone is `Bash(mitra *)`. Claude Code still lets
read-only commands run when there is a shell; the factory checks what a
turn changed. Tokens counted: input, output and cache writes (cache reads
left out). `claude_model` in the settings picks the model. Run once on the
gate (`claude_code_builds_the_gate`): Done in one step, two turns.

**opencode** (`harness = "opencode"`): `opencode run <brief>`, with the
agent's tools in a config of the turn's own. Not run yet (not installed
where this was built), and its tokens are not counted (0).
