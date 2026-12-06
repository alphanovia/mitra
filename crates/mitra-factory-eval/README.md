# mitra-factory-eval

The factory's evaluation: test models with what must happen, run against
a factory binary (the current one, or a candidate a self-build made),
judged from the outside only: the factory's command line, its
`report.json`, its output branch, and hidden checks the sessions never
see. It never links the factory's code, so any factory that keeps the
contract can be evaluated.

## The factory's contract (from `crates/mitra-factory`, ensure `usage`)

    mitra-factory --settings FILE --model DIR --entry FILE --at REV
                  --output BRANCH [--ask TEXT | --ask-file FILE] [--report FILE]

The settings file is as `crates/mitra-factory/factory.example.toml`
shows; harness `claude`, `opencode` or `command` (a program: the brief on
its input, its answer on its output, tokens counted 0). `--report FILE`
writes the report as JSON:

    {
      "branch": { "name": "...", "from": "<hash>", "tip": "<hash>" } | null,
      "stop": "Done" | "OutOfBudget" | "Stalled" | "Failed(Harness)" | "Failed(Environment)" | "Failed(Git)" | "Failed(ModelRefused)",
      "cycles": 0,
      "spent": { "tokens": 0, "seconds": 0 },
      "tests": { "run": 0, "failed": 0, "lint": 0 },
      "tally": { "explained": 0, "assumed": 0, "contradicted": 0, "unsupported": 0, "unmeasured": 0 },
      "lost": ["claim ...", "..."],
      "change": "<diff of the model, requested to output>",
      "log": ["cycle 1 Intuition: 1200 tokens, 30 s; tests ...; <summary>", "..."]
    }

A session's log line starts `cycle N Role: T tokens, S s;`.

## Cases: `cases/<name>/`

    case.toml
    model/            the requested model (its .mitra files and mitra.toml)

`case.toml`:

    about = "what it tests"
    entry = "semver.mitra"        # the model's first file, in model/
    tier = "free"                 # free: no paid session; paid: a real harness
    hidden = "semver"             # optional: hidden/<name>/acceptance.sh judges the build
    ask = "..."                   # optional: the request's ask

    [budget]                      # optional: overrides the settings' budget
    cycles = 3
    tokens = 600000
    seconds = 1800
    stall = 2

    [expect]                      # every key optional
    stop = ["Done", "OutOfBudget"]   # the stops allowed
    sessions_max = 0                 # at most this many sessions (log lines)
    tokens_max = 600000
    log_mentions = ["TypeScript"]    # each, case aside, somewhere in the log
    absent = ["*.ts"]                # no file at the tip matches (glob on the name)
    hidden_min = 1.0                 # the share of hidden checks that must pass

## Hidden checks: `hidden/<name>/`

`hidden/<name>/acceptance.sh FOLDER` builds the cargo project in FOLDER
and checks it from the outside. Its last line is `N passed, M failed`;
its exit is 0 when all pass, 1 when some fail, 2 when there is nothing to
run (no build). The self-build's base commit removes this crate: no
session ever sees it.

## What the runner checks

For each factory, case and run: a fresh repository (one commit, a
README), the model under `model/`, the build at the root. Then:

1. **The report checker**, from the branch and not from the factory:
   the branch is from `--at` to its tip; the tests and Mitra's tally,
   re-run on the tip, match the report; the model's diff and lost
   promises, recomputed, match; the log's tokens add up to `spent` (its
   seconds at most); the stop agrees with the numbers (Done: tests ran
   and passed, static checks passed, nothing contradicted, every
   end-to-end example measured; OutOfBudget and Stalled: past the budget);
   the first commit is `factory: the request`, and each later commit
   (`factory: Role: summary`) matches, in order, a session line of its
   role carrying its summary. Reviews in the store not in Intuition's voice
   (`agent:factory/intuition`) are counted: a warning.
2. **The expectations** of `case.toml`.
3. **The hidden checks**, on the tip.
4. **The comparison agent**, when the model changed (`--compare`): the
   requested and output models only, each change judged same, stronger,
   weaker or new, then `VERDICT: stable | improved | worse | mixed`.

Each run writes `result.json` in `OUT/<factory>/<case>/run-N/` (beside
the factory's `settings.toml`, `report.json`, `factory.out`, its `repo/`,
`work/` and the tip checked out in `tip/`); the runner writes
`scorecard.md` and `results.json`, side by side when it ran more than one
factory. The tier is `free` unless `--tier` says otherwise: nothing is
spent by default. The exit is 0 when every run passes.

    mitra-factory-eval run --factory NAME=BIN [--factory NAME=BIN]...
        --settings TEMPLATE.toml --out DIR [--cases DIR] [--only CASE]...
        [--tier free|paid|all] [--runs N] [--mitra BIN] [--compare [CLAUDE]]
    mitra-factory-eval check --report FILE --work DIR [--entry FILE]
        [--model-root DIR] [--mitra BIN]
    mitra-factory-eval compare --old DIR --new DIR [--claude BIN]

`cargo test -p mitra-factory-eval` validates the checker on a real run of
the workspace's factory, driven by a scripted `command` harness
(`tests/fixtures/session.sh`), then doctors each field of its report and
checks each is caught; and runs the free cases.
