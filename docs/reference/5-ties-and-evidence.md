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
root (the folder of `mitra.toml`), wherever the model sits; code
outside the root is named with `..`, `../server/src/lib.rs/div`.

A contract is tied to a Rust `trait`, `// mitra: implements Network`
above `pub trait Network`. A type a macro declares is tied by the
comment above the macro's call; the item is the one the comment names,
by its last name, and its shape is not checked (no struct is read):

```rust
// mitra: implements Level
enumeration! { Level { Low, High } }
```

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
  `f32` or `f64`, a map or a set. A variant with named fields, `Move {
  x: u32 }`, matches the model's `Move { x: integer }` field by field,
  by name; a tuple struct, `struct Id(u64)`, matches `record
  Id(integer)` value by value.

The reader reviews each tie it checks, by the voice
`machine:mitra/reader`: holding when the shapes agree, failing when
they do not, so `blame` sees a wrong tie.

## Tests that measure

A test says what it measures with a comment, a row as the model's
facts write it:

```rust
// mitra: measures calc::div (6, 2) -> 3
#[test]
fn div_by_two() {
    assert_eq!(div(6, 2), 3);
}
```

`mitra explain` runs the tests itself, at the project's root when it
has a `Cargo.toml` and in the crate of each `--code` folder outside it,
and reads which passed from what they printed:

```text
mitra explain model.mitra --code src
ran `cargo test --no-fail-fast -- --show-output` in …: 3 tests, 3 passed, 0 failed, 0 ignored
```

The command is `system` of the project's toolchain in `mitra.toml`, `[toolchain.rust] system = ["cargo", "test", "--release", "--no-fail-fast", "--", "--show-output"]` for one built for release. In CI, run the tests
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

A test that failed and that nothing in the model explains comes before
everything else `explain` and `blame` say (R020): it measured nothing, or
only what the model agrees with. A report with no contradiction would
read as if all were well.

A measurement is always through a tie: a test of a function with no tie
is reported (R007), since it would say nothing of the real system.

### Tests that show a promise

A test shows a promise through the model: an [evals block](2-parts.md#evals-scenarios-in-given-when-then)
says what the test gives, what it calls and what must come out, the
promise rests on it, `from (every_code_runs)`, and the Rust test is tied
to it by `// mitra: implements codes::every_code_runs`. Mitra then checks
the run against the model. No comment ties a test to the sentence
itself: that a test passed would say nothing Mitra can check.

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
contradicted s::half::smaller at (-8.0) on the way of s::quarter at (-8.0) … 1 way the code went, as the model reads it
contradicted s::half::smaller … 1 way the code went, as the model reads it
```

The test did not see `half` called: that the code went the model's way
is read from the model, by Mitra's own voice `assumed:path`, and each
line that rests on it says so. It weighs as the run it is: the claims of
`half` and of its caller, seen by one test only, are one piece of evidence.
A point a test saw itself (`half` at -8.0, measured) is read
from what it saw instead. Where the system gave another value than the
model, or the test failed, nothing is read on the way.

## Tests you already have

A module of plain Rust tests is read once it says `use mitra::assert_eq;`,
and `use mitra::assert;` for `assert!`. The tests stay as they are. From
[examples/shop/src/lib.rs](../../examples/shop/src/lib.rs):

```rust
    use super::*;
    use mitra::assert_eq;

    #[test]
    fn total_adds_shipping() {
        let cart = Cart { items: 1, cents: 1000 };
        assert_eq!(total(&cart), 1499);
    }
```

The two are of the test crate, below, and take the place of the standard
macros by their name: they assert as those do, with the same messages.
Where what is asserted is a call, they first print it and what it gave,
`mitra: call shop::total (Cart { items: 1, cents: 1000 }) -> 1499`.

- **What is read.** `assert_eq!(f(a), v)`, the call on the left, by path
  or a method on a name (`cart.total()`); `assert!(f(a))` and
  `assert!(!f(a))`. Up to eight arguments. Anything else,
  `assert_eq!(x, 3)` or `assert_eq!(f(a) + 1, 3)`, is asserted and
  measures nothing, and so is a call given a closure written in place.
- **Of which function.** The path is the one Rust resolved, whatever the
  test calls it by, and it must be the whole path of the tie: a helper
  named like a tied function is not taken for it. The project's functions
  tied to nothing are listed once, together (R007); calls of the standard
  library and of other crates are passed over.
- **Values** are written by `Observe`, as below. A type without it does
  not stop the test: a call of a tied function that is lost for it is
  R019.

One thing is asked of the code: a closure inside an argument, such as
`f(Box::new(|x| …))`, may need its types written. Use
`std::assert_eq!` for such a line.

## Tests that write what they saw

`check_eq!` is the same for a test you write for Mitra: it takes a call
only, says so when it cannot print it, and a row through no tie is R007.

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

The call is by path, a method with its receiver first,
`Heater::decide(cold, 18)`, or a method on a name, `cold.decide(18)`:
its row is the same, the type's name from the receiver. The arguments
are passed as in a call, so `sum(&xs)` reaches a `fn sum(xs: &[i64])`
with `xs` a `Vec`, and `&s` a `&str`. Up to eight inputs, the receiver
counted. Values are
written as Mitra writes them by the `Observe` trait: derive it,
`#[cfg_attr(test, derive(mitra::Observe))]`, for a struct or an
enum. The derive names a variant by its enum, `Script::Done`, so a row
reads it even when another enum has a `Done`; the enum is found by its
whole path, or by its own name when one enum alone has it. A row the reader cannot place is R001; through no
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

## Files that are no Rust: checkers

A tie in the store can point at any file: a compose file, a page, a
schema. Its place is the file from the root, then **names inside it**,
never lines, so that it survives an edit above it: a YAML key path, an
element's id, a table's name. From
[examples/deploy/evidence.mitra](../../examples/deploy/evidence.mitra):

```text
tie Deploy::Webapp at "deploy/local/compose.yaml/services/webapp";
```

Mitra never reads such a file. A **checker** does: a command, in
`mitra.toml`, that knows the file's kind. `files` says which tied files
it judges, as `.gitignore` lines:

```toml
[checkers.compose]
command = ["python3", "checks/compose.py", "{file}", "{place}", "{item}"]
files = ["*.yaml", "*.yml"]
```

For each tie whose file it judges, `explain`, `asks` and `blame` run it
at the root (not with `--no-test`), with `{file}` the file
(`deploy/local/compose.yaml`), `{place}` the names inside it
(`services/webapp`, empty for the whole file) and `{item}` the model's
item (`Deploy::Webapp`). The file is the longest start of the place
that is a file. It prints what it saw, a line each, as tests print rows;
its other lines are its own:

```text
mitra: row Deploy::Webapp::port () -> 8080
mitra: holds Deploy::Webapp::restarts
mitra: fails Deploy::Webapp::restarts restart is `no`
mitra: missing no key `webapp` in deploy/local/compose.yaml
```

- A **row** names a function of the tied item, or of a part in it: a
  measurement, by the voice `checker:compose`, and the function is tied
  where the item is. The model's claims are read on it as on any
  measured value: a port of 80 contradicts `claim user_port: p >= 1024`.
- **holds** and **fails** name an ensure of the item: **holds** counts
  for it, **fails** against it, and is loud (X015). A verdict counts for
  the ensure it names only: one that fails says nothing of the others.
  That the checker shows the ensure is a link: the ensure is unsupported
  until a review says so, `seeing "checker:compose"` (X012); the review counts only while
  the checker says that the ensure holds (R008). A checker measures; it is
  never a reviewer (V007).
- **missing** says the place inside the file is not there: R015, with
  the checker's reason. No file at the place is R015 as well.

Explain says what each checker saw, and why an ensure failed:

```text
ran checker `compose` on deploy/local/compose.yaml/services/webapp: 2 rows, 1 hold, 0 fail
```

A checker that does not start, fails having said nothing, or says
nothing of its tie is R017. A line about another item than its tie's is
R007; a `mitra:` line it cannot read, R001. A tie to a place no checker
judges stays an actor's to check. The example's checker,
[checks/compose.py](../../examples/deploy/checks/compose.py), is about
fifty lines of Python.

## Code Mitra compiled

That the code does what the model says is a tie, and a tie needs evidence.
Code written by hand or by an agent has none until a test runs it or
someone reviews it. Code `mitra generate` compiled from the body the model
gives ([chapter 8](8-commands.md)) has some from the start: Mitra's
compiler, the voice `machine:mitra-compile`, says that it does what the
body does. The tie is a tie like any other; only its evidence differs.

So what the model proves of a body holds of the code compiled from it,
with no test:

```text
compiled by Mitra 0.0.0 in gen: 7 functions, their code as it wrote it

explained firm Judgement::told::back 0.85 (b 0.69, d 0.00, u 0.31: 2 for, 0 against, machine:mitra-compile, machine:mitra-check)
explained strong Judgement::told at gen/src/lib.rs/Judgement/told 0.92 (b 0.83, d 0.00, u 0.17: 1 for, 0 against, machine:mitra-compile)
```

The number needs both to be right, the proof and the compiler, so it is
below that of each. A test of the code is another way to the same claim,
and raises it.

- The compiler can be wrong, and then the same way wherever it writes the
  same: all it compiled is **one** piece of evidence. Its weight is a
  setting, `compiler` in `[numbers.weights]`.
- All the function calls counts too. A function with a body must be
  compiled as well; one without must keep its own claims, by what shows
  them, and the proof is no better than that.
- A run that disagrees with the model contradicts the tie all the same.
- `DIR/generate.lock` keeps what was compiled, once every function of the
  crate is written and its tests pass. Edited since, or its body changed in
  the model, the code is no longer what Mitra compiled:
  [R021](codes/R021.md), and only tests and reviews speak for it. A
  function overridden (`--override`) is not compiled, nor is a body an
  agent wrote for a function the model leaves open.

## Proofs of the code

With `[generate] prove = true`, `mitra generate` writes claims on the Rust
for Verus to prove ([chapter 8](8-commands.md)). When `--code` reads that
crate, explain runs Verus on it, each time, as it runs the tests:

```text
ran `cargo verus focus -- --output-json --time-expanded` in gen: 7 claims proved on the code, 0 not proved

explained strong Lists::last_or::last 0.92 (b 0.83, d 0.00, u 0.17: 1 for, 0 against, machine:verus)
```

A claim proved is **explained**: it holds of the real code, for every
input. A test says it for the inputs it tried. No one reviews the proof,
since Mitra wrote what Verus read. Its voice, `machine:verus`, weighs a
proof's weight ([chapter 1](1-ideas.md#trust-numbers)), and no store can
speak with it.

A proof counts only for what was proved. The rest is said first, and never
counts against a claim: Verus failing to prove it does not show it false.

| What happened | What explain says |
|---|---|
| Verus does not prove a function | [G016](codes/G016.md), and the ladder stops at `tested: 1 proof failed` |
| it calls a function not proved | G016: its own proof took what the other claims as given |
| the code changed since generate wrote it | [R021](codes/R021.md): none of its proofs counts |
| a claim, or what it reads, changed in the model | R021: that proof does not count |
| Verus is missing, or stopped | [G017](codes/G017.md), and the ladder stops at `tested: the prover did not run` |

`--no-test` runs no proof, and says so.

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
  holds also counts against that ensure (X015). Several tests: `seeing "test:a", "test:b"`. A name two
  test files share takes its file: `"test:tests/model.rs::each_error_is_found"`,
  and a unit test its crate's: `"test:mitra-lang/src/lib.rs::numbers::tests::opinion"`.
  A doc test is named as the report names it, with or without its line:
  `"test:src/lib.rs - numbers::of"`.

- `… at "5bad71";`, last, is the review's **pin**: a short hash of what
  its voice read. For an ensure that is its sentence, its `from` list and
  what each piece listed says. When one of them changes, the review no
  longer counts, and says so (R018). `mitra explain` and `mitra asks`
  write the pin in each line they ask for. A review with no pin counts
  whatever changed since: explain says how many there are, and `mitra
  asks` writes the pin of each, to add once it is read again.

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

A proof counts here by itself: it needs no run of the system and no
review of a tie. In the list of verdicts, a proved claim the system was
not measured on reads `unsupported … proved in the model`.

An ensure with `from` is read through what it is from, as the link is
written, and a require that names an ensure is that ensure. A step claim
is read over its steps. The tests an ensure is also from never hide a
proof:

| A test in `from` | In the model column |
|---|---|
| holds in the model | changes nothing: it is one scenario. An ensure from such tests alone is `read`, never `proved` |
| fails in the model | the ensure is contradicted |
| plays a live world, or needs what the model doesn't say | only the system can run it: the line says `left to the system: Timer::five`. An ensure from such tests alone is `unknown` |

```text
proved       Sign::sign::bounded (system: explained; check, mc; 3 of 3 cases measured on the system; lent to the system)
contradicted Store::record::once (system: unsupported; mc)
             claim `once` is false on 1 of 4 paths; the first: given … when Store::record(…) then …
model: 40 statements, 31 proved, 2 true on the paths read, 1 contradicted, 3 reviewed, 3 unknown; 1 lent to the system; 12 tests asked
```

A run on the model never moves the system's verdict, up or down, with
one exception, case by case (code Mitra compiled from the model needs no
case measured: [above](#code-mitra-compiled)). A **case** of a function is a way through
its own `if`s and `match`es. A claim the model proves lends itself to
the system once a measured run of the system took **each** case of its
function, giving what the model gives there. Then the claim is held twice
over, by what the runs saw of it and by its proof (`assumed:path`: the
code was seen to decide as the model does).

| Cases measured, agreeing | System |
|---|---|
| none | unsupported |
| some | explained, by those runs alone |
| all | explained, by those runs and by the proof |

A claim is explained once a run of the system was seen to keep it and
none to break it: its number says how much that is. A run that took a
case and disagreed is a contradiction of the system, as always, and the
case lends nothing, whatever other runs of it gave; nor does a case no
run took. The ties are held the same way, by the runs that agree, and
need no review; a review that says a tie does not hold undoes what the
runs of that function show.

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

## End to end

A test of an `evals` block says what the whole system does
([Parts](2-parts.md#evals-scenarios-in-given-when-then)). Explain looks
for a test of the code tied to it, `// mitra: implements Timer::five`,
that played the row's world and measured each call its `when`s make:
the model's `then`s read what the system gave, so they are written once,
in the model. (A test that prints the evals test's own row counts too.)
A unit test of the same call that is not tied to the evals test is a
measure, not the test's run, and the model's own run of the test is no
run of the system. A test no run took is asked for first of
all the tests ([X021](codes/X021.md)), with the tie to write. With
`[explain] e2e = "blocking"`, it is a blocking ask: `explain` and
`asks` exit with 3 while one stands (the default, `"advice"`, never
blocks).

## Strength: fragile, firm, strong

A verdict says what the evidence gives. Its **number** says how sure that
verdict is, read through all that it rests on
([chapter 1](1-ideas.md#trust-numbers)), and **strength** is a word for
the number, with no rule of its own:

| Strength | Number | For example, a claim with |
|---|---|---|
| fragile | up to 0.70 | a test, or a review: 0.67 |
| firm | above 0.70 | a test and a review: 0.75; evals and a test: 0.83 |
| strong | above 0.85 | a proof: 0.92; evals, a test and a review: 0.86 |

The two limits are settings, `[numbers] firm` and `strong`. Explain gives
a strength to each piece that is explained: `explained firm`.

A promise is a chain: its link, then what is below it. So it is less sure
than either, and one with a single reader of its link is fragile whatever
is below.

An ensure is prose, and its `from` narrows it to what can be checked:
someone must read that the narrowing covers the sentence. That is a
review of the ensure's link, `review Timer::counts from (twice::even,
five) holds by "human:ann";`. No other evidence replaces it: with no such
review the ensure is unsupported. Each person who writes one is a
**voice**; the same person twice is one voice, and so is an agent of one
model, whatever its session (`agent:anthropic/opus-5.6/night` and
`…/day`).

The routes that show a promise, its link reviewed, are:

| Route | What it needs |
|---|---|
| its claims | every claim and promise in its `from`, each held by its own evidence: tests that saw it, reviews, a proof of the model lent to the code, Verus on the code |
| its scenario | one evals test of its own, run on the system. On a stub, it also needs what the stub plays of the world |

They share the link, so they add up below it. An environment's promise
gets its scenario only from a test played `live` or on `replay`, never on
stubs: a stub is the model's own guess of the world.

A promise that needs a claim of the world nothing shows, on every route,
is `explained … 0.50, given …`: it follows, and is worth what that claim
is. Test the claim live, and the promise rises with it.

The line of a promise says its **weakest piece**, the one that more
evidence would raise it most by. Explain asks for the next piece, with
the text to write ([X023](codes/X023.md)): first the review of its link,
then a scenario, a measure, a proof, a second voice. `mitra check` ends
with how many promises rest on no evals at all. With `[explain] strength
= "blocking"`, X023 is a blocking ask: `explain` and `asks` exit with 3
while one stands.

## The ladder

The last line of `explain` and `asks` is the **ladder**: how far the
evidence climbs, a rung at a time.

```text
ladder: clean, tested, consistent, cases 12/15, reviewed 27/54, strong 1/4 (stands on consistent; next: cases)
```

| Rung | Complete when |
|---|---|
| clean | no evidence refused |
| tested | tests ran, none failed, no test tied to the model was ignored, and Verus proved every function it was asked |
| consistent | nothing contradicted, in the system or in the model column |
| cases m/n | every case of every proved claim was measured, agreeing |
| reviewed m/n | every review the model needs is written (links, words, checkers' verdicts) |
| strong m/n | every promise is strong |

A rung counts only once those below it are complete: the line says what
the evidence stands on and the next rung. The ladder is a count: it
changes no verdict and no number.

A test tied to the model (a `measures` row) that
`cargo test` ignored showed nothing: it counts neither for nor against,
R005 names it, the summary line ends with `1 tied test ignored`, and the
ladder reads `tested: 1 tied test ignored` until it runs.

**Which column a review counts in.** A review that names a test
(`seeing "test:…"`), a tie (a review of a tied item), or a link (`from`)
is of the system. Any other review is of the model: someone read the
claim and agrees. It counts in the model column only, and explain lists
those reviews once, so that one written after reading the code can name
the test it saw.

## What explain asks you to review

A link, or what a checker says, is only the model's word until
someone reviews it. `mitra explain` ends with each one no review
answers (X012), and the line to write once you have:

```text
ask[X012]: Mitra takes that `Heater::decide::settled` gives `Heater::steady` as written, with no review: what rests on it is unsupported; review the link
 --> Heater::steady
  = help: once reviewed, write in the store `review Heater::steady from holds by "human:<name>" at "c612c9";`
```

```text
mitra explain model.mitra --code src --store evidence.mitra
```
