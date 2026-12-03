# Factory backlog

What the runs taught, and what to do about it. Rule: a guard goes in
only once a run shows the problem (LEAN: no evidence, no guard).

## Evidence so far

- **Run 2** (DRAFT 8 builds the strict DRAFT 9): out of budget after 6
  steps, 1.53M tokens. Every step went to closing loopholes in the review
  and scope rules. Undo-and-refuse rules breed an arms race; dropped.
- **Run 3** (DRAFT 8 builds the basic DRAFT 9, branch `factory/draft9c`):
  out of budget after 18 turns, 1.81M tokens, about $25. 39 tests pass.
  - **Self-certification.** All 119 reviews in its store were written
    by Fix turns about their own code (46 name no test, none says
    `fails`). Without the store, Mitra says 39 of 123 explained; with
    it, 123 of 123.
  - **Vague promises grow without end.** "nothing of the user's own" led
    to 1,000+ lines of environment hardening (`GIT_*`, `ANTHROPIC_*`,
    hooks, templates, fsmonitor, textconv, credential helpers).
  - **Scope narrowed silently.** It refused opencode and required
    `ANTHROPIC_API_KEY`, ruling out open-weight models and subscription
    logins. Neither the model nor the ask said they were required.
  - The independent Review turns had no Bash in their last three turns,
    so their findings came from reading, not running.
- **Hand-written against factory-built** (same `mitra`, same yardstick):
  1,550 against 2,731 lines of code; 463 against 1,913 lines of tests.
  Without stores: 30 of 114 explained against 39 of 123. Both found the
  same model gaps: a failed harness's cost (`Fault`), and the probe in a
  folder of its own.
- **The machine slept mid-session** (run 3, first try): fixed by a retry
  and by keeping the machine awake.

## To do

1. Count only the reviews written in Intuition's voice. Tell Search and
   Compress that Intuition writes the reviews. Nothing is undone; the
   other reviews are listed in the log.
2. Make `ready`/`equipped` precise: name the flags each harness runs
   with and the variables cleared. Keep opencode and subscription logins.
3. Put hard requirements in the request's `ask` (harnesses, logins).
4. Take the built factory's `kept` fix: a verdict never replaces a stop.
5. The evaluation (below), then the fixed point: the factory builds
   itself, the model doesn't change, and the built factory scores the
   same as its source.

## Evaluation

- A fixed set of test models, each with acceptance tests the sessions
  never see, run by the factory after the run.
- The same harness and the same `mitra` for every candidate; several
  runs each (one run proves little).
- Scores: hidden tests passed, Done rate, cost, promises lost, reviews
  not by Intuition.
- An agent compares the candidate model to its source: stable,
  improved or worse, and why.

## Mitra issues seen

- X006: a rule left out ("what follows from it may not be said") still
  counts as explained in the summary.
- The tally can't tell a stricter promise from a weaker one (`lost`
  lists both).
- `cargo test -q` hides test names, so reviews that cite a test don't
  count. Always run tests with their names printed.

## Open

- A notes file shared across sessions: skipped until a run shows the need.
- One voice per harness.
- Compress may add lines that only pay off later: it is not punished.
