# Numbers on core2

`crates/mitra-lang/src/numbers.rs` says how much the evidence says, after judging and
never in it: judgement and its verdicts do not change. Subjective Logic
(Jøsang, 2016) on weighed counts.

```rust
pub struct Settings { pub base_rate: f64, pub prior_weight: f64,  // 0.5, 2
                      pub weights: Weights,                       // test 1, review 1, eval 2, proof 10, compiler 10
                      pub voices: BTreeMap<String, f64>,          // their kind's when not said
                      pub firm: f64, pub strong: f64 }            // 0.7, 0.85
pub struct Belief { pub b: f64, pub d: f64, pub u: f64, pub a: f64 }  // .expected() = b + a·u
                         // one opinion: fused, prop and multiplication all use it
pub fn fused(takings, settings) -> Belief
pub struct Numbers<'e>   // Numbers::of(explanation, settings)
    .prop(p) -> Belief, .strongest_rests(p), .rest(r) -> f64
    .taking_doubt(t), .doubt(suspect), .diagnosis_doubt(d), .rank(blame) -> Vec<(Diagnosis, f64)>
```

- **One proposition, from its takings**: each count weighted by its
  voice (`Settings::voices`), or its kind (`Settings::weights`) when not
  said, and a link no one reviewed 0: `r` for and `s`
  against: `b = r/(r+s+W)`, `d = s/(r+s+W)`, `u = W/(r+s+W)`, expected
  `b + a·u`. What only the model says counts 0: `u = 1`, expected `a`.
  Settings out of bounds are read within them: a base rate in `[0, 1]`,
  weights from 0 to 10³⁰⁰.
- **A piece of the model, from its routes** (`src/trust.rs`, 2026-12-24):
  a route is a full set of pieces that, all good, give it. Its belief is
  the chance that at least one route is good, each piece counted once
  however many routes need it. Read exactly, on a decision diagram; past
  2²⁰ nodes, a lower bound. The k-th piece of evidence for a statement
  adds `w / (before + w + W)`, so n of them give `n / (n + W)`, as above.
- **What a run says at a point, and any disbelief, from its rests**: a rest is as strong as the belief
  that all its takings hold, by Subjective Logic's multiplication
  (Jøsang and McAnally, 2005; each taking its proposition's opinion, or
  its negation's when taken false); the proposition's belief is its
  strongest rest for, its disbelief its strongest rest against; above 1
  together, each in proportion. One operation for every rule of
  judgement, read from what they gave. `!p` reads the rests of `p`,
  swapped, as explain keeps them.
- **Doubt**: a taking is wrong with `1 −` the chance its proposition is as
  it says, every taking of it fused; a measurement or a review with its
  most doubtful taking; a diagnosis with the product of its mistakes':
  suspects that make one same statement, a tie and its review, are one
  mistake, as doubtful as the most doubtful of them.
  `rank` puts the most doubtful diagnosis first.

On div: one test at `(6, 2)` gives `correct(div, (6, 2))` a belief of ⅓
and an expected 0.67. A failed run at `(7, 2)` is doubted 0.33; with 97 runs
there saying 3, the one that saw 4 is doubted 0.99 and blamed first.

## Your choices, flagged (say no to undo)

1. **Multiplication, not a plain product of beliefs**: what only the
   model says has a belief of 0, so a plain product would make every
   contradiction through a tie weigh nothing. Multiplication keeps what
   its uncertainty says.
2. **The product along a rest reads takings as independent.** Two rests
   sharing takings are not added (only the strongest counts), so nothing
   is counted twice across rests, but within a rest correlated takings
   are.
3. **A conjunction of many uncertain points is uncertain**: the all of
   div's 100 points by its cases, one run each, has a belief below 0.001.
   This is Subjective Logic's conjunction. A large all needs many runs a point, a
   smaller prior weight, or another operation for cases: your call.
4. **A measurement's doubt is its weakest taking's**, not the product:
   what one run says at once is not independent.
5. **Counts are only on takings**; a rule explain writes counts one run
   of the checker.
6. **A piece of evidence weighs by its kind** (the user, 2026-12-25): a
   test 1, a review 1, the evals 2, a proof 10, Mitra's compiler 10, settings of the
   project.
   Tests of one claim count once, however many, and so do the evals.
7. **Multiplication moves uncertainty into belief.** It keeps the
   expected value (`0.5 × 1`), not the belief: a taking only the model
   says (`b 0, u 1`) times a check (`b ≈ 1`) has a belief of ⅓. It is read
   only for disbelief: a rest for a piece counts when all of it is evidence.
8. **The number is confidence in the verdict** (the user, 2026-12-25): the
   verdict is the best the evidence gives, the number how easily it breaks.
   A contradiction found below a piece is as sure as what shows it: neither
   the tie nor runs at other inputs make it less so.
9. **The settings were tuned** (2026-12-25) by
   `crates/mitra-lang/tests/tuning.rs`, on a shop whose faults are known:
   984 faults planted one at a time, to see whether blame lists the culprit
   first, and 3,000 shops drawn, to see whether a verdict is right as often
   as its number says. With the prior weight 2 and the weights 1, 1, 2, the
   claims said fragile (0.67) were right 60 times in 100, firm (0.79) 77,
   strong (0.87) 90. Blame named the culprit first 73 times in 100, and
   moves little with the weights. Not tuned: a proof's weight, since no
   wrong proof is drawn. A drawn code is right one time in two, so the
   numbers say too little where most code is right.
10. **What one voice says of two pieces is two pieces of evidence**: a
   reviewer who reads ten links is not one source ten links share. Read as
   one source, the medians on Mitra's model did not move.
