# 5. Ties and evidence

A model only becomes trustworthy when it is tied to the real system and
the system is observed.

## Ties

A **tie** says that a piece of the system is a piece of the model. In
Rust, it is a comment above the item. From
[examples/div/src/lib.rs](../../examples/div/src/lib.rs):

```rust
// mitra: implements calc::div
pub fn div(a: u32, b: u32) -> u32 {
```

The tie's place is the file, then the `mod` and `impl` around the item,
then its name: `src/lib.rs/div`. The file is read from the project's
root (the folder of `mitra.toml`), wherever the model sits.

## Where the model lives

A model file can sit anywhere in the project. The habit Mitra suggests
is beside the code it models: `check.mitra` next to `check.rs`. Mitra's
own code is modelled that way: each `<crate>/src/<module>.mitra`, under
`crates/` and `rust/`, holds one module's part, and `crates/mitra-cli/src/main.mitra` is the
whole, naming the others' parts, which Mitra finds in the project ([chapter 7](7-contracts-and-use.md#use)).

The model never writes a tie (P026): it says what the system should be,
and stays the same whatever code is written for it. A tie the code does
not carry is written in the store instead, `tie` then the item, then
its place. From [examples/fall/evidence.mitra](../../examples/fall/evidence.mitra),
a tie to something that is not code, the drop in a lab tower:

```text
tie stone::drop at "lab/tower/stone";
```

A store's tie is read before the rest of the store, wherever it is
written. Its item must be a part, record, enum or function of the
model, and a place in a Rust file must be in the code read, with an
item there (a `fn`, `struct`, `enum`, `trait`, `type`, `mod`, `impl`, `const` or `static`): otherwise it is R015 and
is not read. A place that is no Rust file is not code: an actor checks
it. A comment follows its item through a rename on its own; a store's
tie is changed with it.

A tie is itself a statement: "this code is that function". It can be
wrong, and `blame` will say so when it probably is. Nothing holds it but
a taking: the reader's, for a record or enum whose struct agrees (below),
or a review of the item.

## Records tied to structs

A record tied to a Rust struct, or an enum to a Rust enum, is checked
against it each time the code is read. From
[examples/heater/src/lib.rs](../../examples/heater/src/lib.rs), tied to
the part's `record { target: integer, on: bool }`:

```rust
// mitra: implements Heater
pub struct Heater {
    pub target: i64,
    pub on: bool,
}
```

- Fields match by name, in any order; private fields count. A field on
  one side only is R011, unless the record ends with `..`: then the
  struct may hold fields the model does not state.
- Types are checked, never converted: every value of the Rust field
  must be one of the model's type (R012). `i8` to `u128` and `BigInt`
  fit `integer`; `u8` also `byte`; `String` and `&str` fit `[~char]`;
  `Vec<T>` and `[T; N]` fit `[T]`; `Option` and `Result` std's; a
  tuple a tuple; `Box`, `Rc`, `Arc` and `&` what they hold; a struct
  tied to a record, that record.
- Variants of an enum match by name, and what each holds by order and
  type.
- Type parameters match by place: `enum Fault<F>` against the model's
  `enum Fault<F>`, a parameter where the other has the one at its place
  (R012 when they have not as many).
- A form the model has none of yet is R013, and the tie is not checked:
  a tuple struct, a variant with named fields, `f32` or `f64`, a map or
  a set.

The reader reviews each tie it checks, by the voice
`machine:mitra/reader`: holding when the shapes agree, failing when
they do not, so `blame` sees a wrong tie.

## Tests that measure

A test says what it measures with a comment, a row as the model's
examples write it:

```rust
// mitra: measures calc::div (6, 2) -> 3
#[test]
fn div_by_two() {
    assert_eq!(div(6, 2), 3);
}
```

`mitra explain` runs the tests itself, at the project's root when it
has a `Cargo.toml`, and reads which passed from what they printed:

```text
mitra explain model.mitra --code src
ran `cargo test --no-fail-fast -- --show-output` in …: 3 tests, 3 passed, 0 failed, 0 ignored
```

The command is `[test] command` in `mitra.toml`. In CI, run the tests
yourself and give what they printed, `--report report.txt`; `--no-test`
runs none. A test binary that crashed before its result is listed
(R009): its tests after the crash measured nothing.

Every test counts, wherever it is: a `#[cfg(test)]` module in `src/`,
`tests/`, examples, benches and doc tests, in every crate of a
workspace. A unit test is matched by its crate and module: `opinion`
in `crates/mitra-lang/src/numbers.rs` is the run
`numbers::tests::opinion` of `mitra_lang/src/lib.rs`, not the one of
the same name in another crate. A test line Mitra cannot read, or a
binary whose `test result:` counts more tests than Mitra read, is
listed (R010).

A test that passed saw its row. One that failed saw something else at
those inputs. A test that ran and measures or shows nothing Mitra knows
is listed (R004), never dropped silently.

A measurement is always through a tie: a test of a function with no tie
is reported (R007), since it would say nothing of the real system.

### Tests that show an ensure

Most tests check something no row says: that every code has a page,
that a file reads back. Such a test is tied to the ensure it shows,
said in words:

```rust
// mitra: supports codes::documented
#[test]
fn every_code_has_a_page() { … }
```

The ensure is words, so nothing Mitra can evaluate checks that the
test shows it: that it does is assumed, by Mitra's own voice
`assumed:test` (weighed as a link no one reviewed, `[numbers] link`),
and the ensure is **assumed**:

```text
assumed      codes::documented … assuming 1 test shows what it is tied to
ask[X012]: Mitra assumes the test `tests::every_code_has_a_page` shows `codes::documented`, as its comment ties it, with no review: what rests on it is assumed; review that it does
 --> codes::documented
  = help: once reviewed, write in the store `review codes::documented holds by "human:<name>" seeing "test:tests::every_code_has_a_page";`
```

The review the ask gives, of the ensure seeing the test, lifts it: the
ensure is explained while the test passes. A tied test that fails is
loud: X015 says so, and it counts against the ensure, which is then
contradicted, still assuming the test shows what it is tied to. A tie
to what is no ensure is V009; `supports` above what is no test, R003.

### The functions a measured run went through

A test of `quarter` saw only what `quarter` gave. Where that is what
the model gives, explain also runs the model's `quarter` at that point,
and reads the claims of each function it calls, and of the record each
gives, at the point the model called it:

```mitra
subject s {
    fn half(x: rational) -> y: rational { x / 2.0 } where {
        claim smaller: y <= x;
    }
    fn quarter(x: rational) -> y: rational { half(half(x)) }
}
```

with `tie s::half at "src/lib.rs/half";` and `tie s::quarter at
"src/lib.rs/quarter";` in its store.

```text
contradicted s::half::smaller at (-8.0) on the way of s::quarter at (-8.0) … assuming 1 way the code went as the model reads it
contradicted s::half::smaller … assuming 1 way the code went as the model reads it
```

The test did not see `half` called: that the code went the model's way
is assumed, taken by Mitra's own voice `assumed:path` (weighed as a
link no one reviewed, `[numbers] link`), and each line that rests on it
says so. A point a test saw itself (`half` at -8.0, measured) is read
from what it saw instead. Where the system gave another value than the
model, or the test failed, nothing is read on the way.

## Tests that write what they saw

The test crate (`rust/mitra-rust-test`, a dev-dependency named `mitra`:
`mitra = { package = "mitra-rust-test", path = … }`) writes the
row for you. `check_eq!` calls the function, prints the row it saw,
then asserts. From [examples/heater/src/lib.rs](../../examples/heater/src/lib.rs):

```rust
#[test]
fn heats_below_the_target() {
    let cold = Heater { target: 20, on: false };
    mitra::check_eq!(Heater::decide(cold, 18), Heater { target: 20, on: true });
}
```

It prints `mitra: row Heater::decide (Heater { target: 20, on: false }, 18) -> Heater { target: 20, on: true }`,
and `mitra explain` reads it as a measurement by
`test:tests::heats_below_the_target`, of the model's function tied to
`Heater::decide` (`// mitra: implements Heater::decide`). The row is
what the system gave, whether the test passed or not. `check!(f(a))`
does the same for a function that gives `bool`, and asserts `true`.

The call is by path, a method with its receiver first. Values are
written as Mitra writes them by the `Observe` trait: derive it,
`#[cfg_attr(test, derive(mitra::Observe))]`, for a struct with named
fields or an enum. A row the reader cannot place is R001; through no
tie, R007.

### What the environment gave a test

A function that reads the environment is tested with a fake of it. The
fake says what it gave with `given!`, which prints it and gives the
value back. From [examples/heater/src/lib.rs](../../examples/heater/src/lib.rs):

```rust
    #[cfg(test)]
    pub fn temperature() -> i64 {
        mitra::given!(Room::temperature(), NOW.get())
    }
```

The path is the model's function with no body (`environment Room`), as
written; it is never called. The arguments, if any, are what the
environment was called with: `given!(Clock::hour(day), 7)`. It prints
`mitra: given Room::temperature () -> 18`. The givens a test printed
since its last row are the world of its next row, so the test
`ticks_on_what_the_room_reads` is read as
`measure given Room::temperature() -> 18 when Heater::tick(Heater { target: 20, on: false }) then Heater { target: 20, on: true }`,
and explains `correct(Heater::tick, (Heater { target: 20, on: false }) given Room::temperature() -> 18)`.
Like any measurement, the environment's function needs a tie, here on
the real thermometer (`// mitra: implements Room::temperature`). A
given no row of its test follows is R014.

A run may call the environment many times. The givens are read as a
model's `given` is, a table matched by arguments: `Clock::hour(1) -> 9`
and `Clock::hour(2) -> 17` are two rows, and the model's run reads the
one at the arguments it calls with. The same call printed twice with
the same answer is one row. The same call with two answers, a retry
that fails then works, is R016: answers in turn are not read yet, and
the run is refused rather than read in part.

## Tests of an evaluation

A test of an evaluation ([chapter 2](2-parts.md#evaluations)) is judged
twice. `check` runs it on the model, entry by entry: false is
[A029](codes/A029.md), naming the entry; a call with no value there
leaves that run unknown, said with the call. `explain` judges it on the
system: a Rust test runs it on each entry, says each real call with
`given!`, and prints its verdict with `check!`; its function is tied to
the test. From [examples/evaluation/src/lib.rs](../../examples/evaluation/src/lib.rs):

```rust
    // mitra: implements Spotting::noise
    fn noise(e: Spotting) -> bool {
        !e.m.text.is_empty() || screened(&e.m) == Verdict::Noise
    }

    #[test]
    fn spotting_noise() {
        for e in mitra::entries::<Spotting>("labelled.values") {
            mitra::check!(noise(e));
        }
    }
```

Mitra then runs the **model's** test in the world that run gave, the
real gate's answers: true at every entry, the test is explained; false
at one, contradicted. The Rust verdict is only compared: a Rust test
that says otherwise than the model's test in its own world does not
judge as the evaluation does ([X024](codes/X024.md)). A test no run
measured is asked for ([X022](codes/X022.md)), and so are the entries
no run measured ([X023](codes/X023.md)).

`mitra::entries::<T>(path)` reads a file of Mitra values, one per line,
as the model does; derive `mitra::Parse` for `T` as for `Observe`. A
line that is no `T` stops the test with its file and line.

Entries the system reads (`fn from`) are what a measured run of the
code tied to it gave at the place: a test prints that row with
`let runs = mitra::measure!(read("runs.jsonl"));`, which calls the
reader once, prints its row and gives back the entries, asserting
nothing. A test that calls no function of
the system is then judged on those entries directly, by the reader's
run.

## The store: evidence by hand

Not all evidence comes from tests. A store is a file of measurements,
reviews and ties, from [examples/div/evidence.mitra](../../examples/div/evidence.mitra):

```text
measure calc::div (7, 2) -> 4 by "human:ana";
review calc::div::spec holds by "human:bo" seeing "test:tests::div_by_two";
```

- `measure f (inputs) -> result by "voice";` is one run seen by hand.
  `count 4` says it was seen four times; `failed` that the function gave
  something else.
- `measure given sun::light() -> 2.0 when stone::heat(5.0) then 10.0 by "voice";`
  is one run in a world: what the environment gave it, then the call,
  then the result. The world is part of the point judged:
  `correct(stone::heat, (5.0) given sun::light() -> 2.0)`. Monday's
  light and Tuesday's are two points, each explained or contradicted on
  its own. An all over what a function takes holds in every world, so
  one world is an instance or a witness of it, never a case of a proof
  by cases. `when f(x) then y` alone is `f (x) -> y`. A given the store
  cannot read (a function with a body, none of the model, or not of its
  types) is R006. One function may be given at several arguments,
  `given Clock::hour(1) -> 9, Clock::hour(2) -> 17`, each a row; the
  same call with two answers is R016.
- `measure when Notes::save("hi") then 2, Disk::write("notes.txt", "hi") by "voice";`
  says what the function gave, then the calls the system made to the
  environment. Each listed call the model's run does not make, `_` any
  argument, counts against `correct(Notes::save, ("hi"))`. The value
  comes first; a call no function with no body of the model takes is
  R006. A measurement that `failed` compares no call.
- `review path holds by "voice";` (or `fails`) is one voice's judgement
  of a claim, rule, require, ensure, or tied item.
- `tie path at "place";` says the item at `path` is what is at
  `place`, as a `// mitra: implements` comment above it would (see
  [Ties](#ties)). It has no voice: who vouches for a tie writes a
  review of the item.
- `review path from holds by "voice";` reviews a **link** instead: that
  what an ensure is `from` gives it. An ensure with several lists names
  the one, `from (a::x, b::y)`.
- `… seeing "test:name";` says the voice saw that test pass. The review
  counts only while it passes: when it fails, or does not run, it is
  dropped (R008). A test that failed under a review saying an ensure
  holds also counts against that ensure, as a test tied to it (X015). Several tests: `seeing "test:a", "test:b"`. A name two
  test files share takes its file: `"test:tests/model.rs::each_error_is_found"`,
  and a unit test its crate's: `"test:mitra-lang/src/lib.rs::numbers::tests::opinion"`.
  A doc test is named as the report names it, with or without its line:
  `"test:src/lib.rs - numbers::of"`.

A **voice** says who: `human:name`, `agent:vendor/model/session`,
`machine:tool`. Tests are `test:name`, and only measure: a review by a
test is refused (V007). One voice reviews one statement, or one link,
once.

## The model and the system

Explain keeps two questions apart:

1. **Is the model right?** Its bodies keep its claims, its claims give
   its ensures. Mitra's own runs answer this: `check` and `mc`.
2. **Does the system do it?** Only the system answers: tests,
   measurements, ties, reviews of the code.

So each statement gets two verdicts. The system's is the one above. The
**model column** comes from runs on the model alone:

| Model verdict | Means |
|---|---|
| proved | true on every value and every path: by bounds, every point, or every path `mc` reads |
| read | true on the paths `mc` read, but a budget cut it short |
| contradicted | false in the model, with the row where |
| reviewed | no run decides it, and a person who read it agrees |
| unknown | no run decides it |

An ensure with `from` is read through what it is from, as the link is
written. A step claim is read over its steps.

```text
proved       Sign::sign::bounded (system: assumed; check, mc; 3 of 3 cases measured on the system; lent to the system)
contradicted Store::record::once (system: unsupported; mc)
             claim `once` is false on 1 of 4 paths; the first: given … when Store::record(…) then …
model: 40 statements, 31 proved, 2 true on the paths read, 1 contradicted, 3 reviewed, 3 unknown; 1 lent to the system; 12 tests asked
```

A run on the model never moves the system's verdict, up or down, with
one exception, case by case. A **case** of a function is a way through
its own `if`s and `match`es. A claim the model proves lends itself to
the system once a measured run of the system took **each** case of its
function, giving what the model gives there. What is lent is taken by
`assumed:path`: that the code decides as the model does is assumed,
weighed as a link, until a review of the tie says so. A run that took a
case and disagreed is a contradiction of the system, as always; a case
no run took lends nothing.

The model also says which tests to run on the system, after the reviews
it asks for:

| Ask | A test for |
|---|---|
| [X017](codes/X017.md) | a case of a function the model holds its claims on, which no measured run took, with a row that takes it |
| [X018](codes/X018.md) | a case the model breaks: once the model is fixed, keep the row as a test |
| [X019](codes/X019.md) | a promise the model needs of a function with no body that nothing makes (`mitra search`) |
| [X020](codes/X020.md) | a claim kept at every step or turn: a property to test over many inputs of the code |

At most `[explain] asks` of them are shown (20), the others counted;
`mitra asks` lists every ask, by kind ([chapter 8](8-commands.md#asks)).
`[explain] runs = false` turns the model column off.

## End to end and the ladder

An example of the model (not of a function) says what the whole system
does. Explain looks for a measured run that took it: the same function
called with the same inputs and givens, a value seen, and what the row
says given. An example no run took is asked for first of all the tests
([X021](codes/X021.md)), with the row to write as a test. With
`[explain] e2e = "blocking"`, it is a blocking ask: `explain` and
`asks` exit with 3 while one stands (the default, `"advice"`, never
blocks).

The last line of `explain` and `asks` is the **ladder**: how far the
evidence climbs, a rung at a time.

```text
ladder: clean, tested, consistent, e2e 3/5, cases 12/15, reviewed 27/54 (stands on consistent; next: e2e)
```

| Rung | Complete when |
|---|---|
| clean | no evidence refused |
| tested | tests ran, and none failed |
| consistent | nothing contradicted, in the system or in the model column |
| e2e m/n | every end to end example of the model was run on the system, agreeing |
| cases m/n | every case of every proved claim was measured, agreeing |
| reviewed m/n | every review the model needs is written (links, words, tied tests) |

A rung counts only once those below it are complete: the line says what
the evidence stands on and the next rung. End to end comes before
cases: a system run whole first, then every branch. The ladder is a
count: it changes no verdict and no number.

**Which column a review counts in.** A review that names a test
(`seeing "test:…"`), a tie (a review of a tied item), or a link (`from`)
is of the system. Any other review is of the model: someone read the
claim and agrees. It counts in the model column only, and explain lists
those reviews once, so that one written after reading the code can name
the test it saw.

## What explain asks you to review

A link, or an ensure said only in words, is only the model's word
until someone reviews it. `mitra explain` ends with each one no review
answers (X012), and the line to write once you have:

```text
ask[X012]: only words say `Heater::steady`, and nothing below gives it: review it, seeing the test that shows it if one does
 --> Heater::steady
  = help: once reviewed, write in the store `review Heater::steady holds by "human:<name>" seeing "test:<name>";`
```

```text
mitra explain model.mitra --code src --store evidence.mitra
```
