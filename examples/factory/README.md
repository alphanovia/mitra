# Factory

A software factory fed by a Mitra model. Agents from a registry, one per
kind of turn (implement, review, fix, refactor, test, prove), each on a
coding harness (Claude Code, opencode, or a fake so tests need no
inference), work in steps of turns. After every turn the tests, Mitra and
the last review decide whether the run is done.

In: a model, a git revision, an output branch, and whether to build from
scratch or from the diff. Out: a branch of commits from that revision
(the request's state, then one commit per turn kept, each named by the
agent's own summary), and a report: how the run stopped, Mitra's tally,
the tests, the old, requested and output models, the promises the
output model lost, the model changes set aside as proposals, the remarks of a diff, the agents' reasoning, the
factory's log (a line per turn: its kind, cost, outcome, tests and
verdicts) and the reviews.

A **layered** build (`layered = true`) builds the model a layer a step:
the `.mitra` files in the order they use each other, files that use each
other in one layer; each brief names the layer's files. The steps after
the layers mend the whole model.

The model: start at `src/factory.mitra`. Choices still open are marked
CHOICE TO CONFIRM (Fn).

## What keeps a run honest

- The goal is judged after every turn, and is met only once a **review
  approved** the last change (`reviewed = true`, the default): a review
  ends its answer with `VERDICT: approved` or `VERDICT: changes needed`.
- The goal is judged on the **run's model**: changing the model is how a
  run mends what it finds, so an agent may unless its settings say
  `model = false` (for a model that is exactly what you want). A change
  Mitra reads is kept; each brief shows how the run changed the model,
  the review is asked to judge it, and the report **lists every promise
  of the requested model the output dropped or reworded** (`lost`). A
  change Mitra cannot read, or from an agent that may not change the
  model, is **set aside** as a proposal in the report: the model is
  written back and the rest of the turn is judged on its own.
- Some test must run: a run with none is never done.
- A contradiction anywhere (a claim, the code, a row) blocks the goal,
  even under an ensure a passing test holds up.
- Each test of the **floor** (the last test run where all passed) must
  still pass, by name: a turn whose tests all pass but drop one is thrown
  away, over one turn or several (a turn that breaks the build is kept, to
  be mended, and the floor stays where it was).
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
    cargo test --release                        # 53 tests; 25 end to end on real git repositories, fake harness
    cargo test --release -- --ignored claude_code --nocapture   # one real run with Claude Code (spends inference)
    mitra check src/factory.mitra
    mitra explain src/factory.mitra --code src --code tests

    cp factory.example.toml factory.toml        # set repository and folder
    cargo run --release --bin factory -- --settings factory.toml \
        --model path/to/model --entry src/model.mitra --at <revision> \
        --output factory/out --mode scratch [--build-root R] [--model-root R]

## Proving more: the Prove turn

An ensure said in words is **explained** only once a review lifts the
link or the test tie Mitra assumes (X012): bodies alone explain claims,
not ensures. A Prove agent (the model only, no code) writes bodies, or
parts of them, where the code shows what an opaque function does, and
writes the reviews Mitra asks for in `evidence.mitra` beside the model, in
an `agent:` voice. Each line of `mitra explain` names the voices it rests
on, so what rests on an agent's word shows; `mitra.toml`'s
`[numbers.voices]` says how much that word weighs.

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
