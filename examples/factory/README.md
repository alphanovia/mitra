# Factory

A software factory fed by a Mitra model. Agents from a registry, one per
kind of turn (implement, review, fix, refactor, test), each on a coding
harness (opencode, or a fake so tests need no inference), work in steps;
the tests and Mitra decide whether another step is needed.

In: a model, a git revision, an output branch, and whether to build from
scratch or from the diff. Out: a branch of commits from that revision
(the request's state, then one commit per turn kept), and a report: how
the run stopped, Mitra's tally over the model's ensures, the tests, the
old, requested and output models, the remarks of a diff, the agents'
reasoning, the factory's log and the reviews.

The model: start at `src/factory.mitra`. Choices still open are marked
CHOICE TO CONFIRM (Fn).

## Build, run, test

    cargo build --release -p mitra-cli          # at the repository's root: the mitra the tests use
    cd examples/factory
    cargo test --release                        # 29 tests; 12 end to end on real git repositories, fake harness
    mitra check src/factory.mitra
    mitra explain src/factory.mitra --code src --code tests

    cp factory.example.toml factory.toml        # set repository and folder
    cargo run --release --bin factory -- --settings factory.toml \
        --model path/to/model --entry src/model.mitra --at <revision> \
        --output factory/out --mode scratch

opencode is called as `opencode run <brief>`, with the agent's tools in
a config of the turn's own; it has not been run yet (not installed where
this was built), and its tokens are not counted yet.
