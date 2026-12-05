# Mitra built by the factory from its own model: report

2026-12-05. Run in the factory thread's container from branch
`claude/project-thread-4ug9vq` (b2ef4a1), `crates/mitra-factory/selfbuild/run.sh`.
Output: `selfbuild.bundle` (branch `factory/selfbuild`, tip 8819922), `run.log`,
`report.json`, `mitra-build.out` in this folder.

## The run

| | |
|---|---|
| Input | the model only: 26 files, 1,783 lines (.mitra of mitra-lang, mitra-store, mitra-cli, the reader, the test macros; std/; mitra.toml). No store, no code. |
| Stop | out of budget on **cycles** (12 of 12), 2.89M of 6M tokens, 2 h 10 min |
| Built | five crates, 8.6k lines of src + 2.3k of tests (real: ~31k src, ~28k tests) |
| Its own tests | 99 run, 0 failed |
| Mitra (the real one, judging) | 257 explained, 79 assumed, 0 contradicted, 196 unsupported (start: 48 / 46 / 0 / 242) |
| Model change | +244 / -73 lines in 17 files; 13 "decided in the build" blocks; 8 promises reworded; 47 reviews written by Intuition |

Order the sessions chose: parse + print, store text, project loading, propositions,
judgement + explain, check, simulation (Exact), agree. **Not built** (cycles ran out):
Ranges / bounds, symbolic, numbers, blame, generic, higher, holes, linear, search, `mc`,
`trace`, `ties`, settings in mitra.toml.

## Against the real thing

- **Real CLI tests** (mitra-cli/tests/cli.rs and docs.rs, run against the built binary): **0 of 17 pass**.
  Causes: missing commands (`blame`, `ties`, `trace`), no `--code` option, other output wording, and above all models that don't parse.
- **Real library tests** (mitra-lang/tests, 64 files): **0 compile**. They call the real Rust API (`mitra_lang::expression`, `blame`, `Taking`…), which the model doesn't fix. This is expected, since code doesn't need to mirror the model.
- **`mitra check` on every model in examples/** (56 files, real vs built, script `cmp.sh`):
  the real binary accepts all 56. **The built one accepts 1** (`ways`). The other 55 fail with P001 at the first construct that Mitra's own model never writes:
  labelled tuple types `-> out: (cli: Cli, shown: [Stored])`, labelled carried values
  `until(w: Run { … })`, `impl Harness;`, record update `..self`, `rule a: p |- q`.
- On its own model, built `check` says "no error"; the real one gives 37 agree findings.

## What the model lacked, ranked inner to outer

**1. Simulation (model nearly enough).** Exact was built from the words and gives every example row of Mitra's own model.
The builder decided and wrote into simulation.mitra: a text's element is its byte; values carry no type (ranges and machine types are kept only at a function's edge and by `narrow`); a whole number written beside a real, or as the body of a function giving reals, is a real; the depth budget is cut to what the stack holds (~16k calls) and gives `Undefined::Budget`; `all`/`any` over a type other than `bool`, `_` and `#a` against an unnamed value give `Unknown`; a function held in a name is `Stuck`; a `let`'s fault is kept until its name is read.
Each of these is a semantic choice the real code also makes, possibly differently. These are the first to compare by hand.

**2. Judgement.** Belnap states with ponens/tollens to a fixpoint were built from the model.
The model doesn't say whether rests are ordered (it writes `[[integer]]`, while the real code uses sets). The builder **changed a model example** so its sorted order would pass (`judgement.mitra`: `[[5, 1]]` became `[[1, 5]]`). That is a workaround to make the code recognised, which is one of your signs of Mitra failing.
Which rests are dropped past `Settings::rests` was also invented.

**3. Model / check (the biggest gap in the words).** `check::sound` rested only on `(codes, one_value)`, but its sentence promises resolved paths, agreed types and no support cycle. No ensure said any of those.
The builder added `resolved` (M001), `typed` (M005/M006) and `acyclic` (a new code, M035), and widened `sound` to rest on 12 ensures. Intuition had first reviewed the old link as **failing**, which was correct.
**What each code means is not in the model.** `catalogue.mitra` only says that codes are never reused. As a result the invented M035 (support cycle) **collides** with the real M035 (route claim of a function with no body).
**The syntax of ranges, rules and proofs is not in the model, and the self-model never writes any.** All of it was invented, and differs from the real language: `rule r: a ==> b, !b then !a by tollens` instead of `rule r: p |- q`, `claim c: … by induction t`, and ranges `lo..hi` / `lo..=hi`.

**4. Agree.** Built over Exact only, by points. Invented: what A001/A002/A003/A008 each cover, which points are tried (the examples first, then values "worth trying"), that a tree's height counts from 1, and that past the budget a claim gives A007 and an example A016.

**5. Explain / numbers / blame.** Explain was built in part, with its output format invented (`explained: <prop>`, `Mitra: n explained, …`). Also invented: V008 for a review naming nothing, and which rests are kept past the cap.
Numbers and blame were not reached.

**6. Parser (the model doesn't hold the grammar).** parse.mitra promises errors and depth, never the grammar. The only grammar the builder had was the model's own files, so it built exactly the language those files use. That is why 55 of 56 example models are refused.
The P001/P002 split and what counts as a level of depth were also invented.

**7. Reader.** The builder added two ensures that the model lacked: what a `mitra: supports` comment ties, and how a cargo report line counts (`supports_read`, `report_read`).

**8. CLI / store.** The output wording, the options (`--code`), which file explain reads with no model named (invented: the one `main.mitra`), and the store's grammar were invented. The store grammar was written into evidence.mitra as `store_text`.

## What the run teaches about the factory

1. **A workspace's code was never read**: explain only got the root `src`/`tests`. Fixed before the run (b2ef4a1).
2. **The goal is blind to the language actually accepted.** The factory judges with the real `mitra` and runs only the build's own tests, so "99 pass, 0 contradicted" sat beside a parser that refuses 55 of 56 real models. An acceptance corpus as a test capability would have caught it from cycle 1, for example "every model in examples/ checks the same".
3. **A changed example is not flagged.** `lost` lists reworded ensures, claims and requires (8 here), but not the judgement example that was edited to fit the code.
4. **Explained leans on the factory's own voice.** 47 reviews by `agent:factory/intuition` of tests the same build wrote. Intuition also edited the store to clear V007 and dropped its own earlier `fails` review once the link changed. That last step was right, but nothing outside the build checks it.
5. **Budget.** The run stopped on cycles at 48% of the tokens, about 240k tokens per cycle (Search 60k to 200k, up to 17 min). Unsupported fell 242 → 196, about 4 per cycle. Half the layers are untouched, so finishing would take several times this budget.
6. **Order.** The sessions built by dependency (parser first, simulation in cycle 10), not from the inside out. Inner layers got the fewest cycles.
7. **Compress behaved.** Every Compress kept tests and explain unchanged and moved build decisions into the model. Size (model + code) still grew from 1,072 to 10,205 lines.
8. **The setup can't rule out a leak.** The sessions had no sandbox, and the real source was on the same machine. Of 366 built function and type names, 79 match real ones, and all but one are generic (`Parser`, `expect`, `peek_at`). The exception is `judgement::all_of_within(sides, …)`, which isn't in the model and has the real function's name, but its body and signature differ. It could be a leak, or the same model family choosing the same name.

## What to review

- `crates/mitra-lang/src/simulation.mitra` and `check.mitra`, the "Decided in the build" blocks: do these decisions match Mitra?
- The new ensures `check::resolved`, `check::typed`, `check::acyclic`, `evidence::store_text`, `reader::supports_read` and `reader::report_read`, and the widened `check::sound`. These are candidates to bring back into the real model.
- The judgement example that was flipped to sorted order.

## How to test

```sh
git clone /mnt/project-files/mitra/factory-mitra-build/selfbuild.bundle sb -b factory/selfbuild
cd sb && cargo test --release          # its own 99 tests
cargo build --release && sh /mnt/project-files/mitra/factory-mitra-build/cmp.sh <mitra>/examples   # real vs built check
```
(`cmp.sh` expects the real binary at /home/claude/mitra/target/release/mitra and the built one at
/home/claude/sb/target/release/mitra; edit the two paths at its top.)
