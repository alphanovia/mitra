# 8. The commands

```text
mitra check MODEL [--points N] [--json FILE]
mitra explain MODEL [--code DIR]... [--report FILE | --no-test] [--store FILE]... [--json FILE]
mitra asks MODEL [--code DIR]... [--report FILE | --no-test] [--store FILE]...
mitra blame MODEL [--code DIR]... [--report FILE | --no-test] [--store FILE]...
mitra mc MODEL [--fn PATH | --step PATH [--init PATH] [--depth N]]
mitra search MODEL [--keep-givens]
mitra trace MODEL [--fn PATH]
mitra diff BEFORE AFTER
mitra ties MODEL [--code DIR]... [--store FILE]... [--all | --missing]
mitra generate MODEL (--plan [--out DIR] | --out DIR [--bin NAME | --lib] [--crate KEY] [--continue | --clean] [--override PATH]... [--compile PATH]...) [--code DIR]... [--store FILE]...
```

- `MODEL`: a `.mitra` file of the project. Paths in ties
  (`src/lib.rs/div`) are read from the project's root. Options may come
  before it or after it. `mitra --help` prints the usage.
- `--code DIR`: Rust code to read for ties and measuring tests. Give it
  more than once for several folders. Code outside the root is named
  from it with `..`: `--code ../server` reads `../server/src/lib.rs`, and
  a store tie writes that place.
- `--report FILE`: what the tests printed, read instead of running them
  (`cargo test --no-fail-fast -- --show-output > report.txt 2>&1`), for CI.
  Without it, `explain`, `asks` and `blame` run the toolchain's `system` command (`[toolchain.rust] system`) at the root
  when it has a `Cargo.toml`, and in the crate of each `--code` folder
  outside it (the nearest folder up with a `Cargo.toml`), read the outputs
  as one report, and say where it ran and how many tests passed. A crate
  inside the project that is a workspace of its own, as the one `mitra
  generate` writes, has tests the project's `cargo test` does not run:
  they are run too, when its files hold a tie.
- `--no-test`: run no tests, read no report, and run no checker.
- `--store FILE`: measurements, reviews and ties written by hand. Give
  it more than once for several files: they are read as one, and a
  finding names the file it is in. A run that gives none reads those
  `[explain] stores` of `mitra.toml` names (`ties` and `generate` too).
- `--json FILE`: `check` and `explain` also write what they say to
  FILE, for another program to read ([below](#--json)).
- `--points N`: the most points `check` tries per comparison (default 64).

## check

Reads the model alone. First whether it is **well formed** (it parses,
names resolve, types fit): the first problem is an error, and nothing
else runs. Two kinds of error stop nothing, as the rest still reads: a
promise that rests on nothing ([M043](codes/M043.md)), and a subject's
function the model says nothing of ([M044](codes/M044.md)). Each is
listed, and the exit code is 1. Then **agree** compares what the model says twice (bodies,
claims, facts, evals tests, contracts) and gives findings. The claims of a step
function (`steps from`, [chapter 3](3-functions.md#steps-from-a-start))
are read over its steps, as `mc` reads them.

```text
check: well formed; agree: 9 comparisons, 9 hold, 0 findings
1 of 1 promises rest on no evals of their own: `mitra asks` writes a first scenario for each
```

With either error, the line says so instead:

```text
check: not well formed, 2 promises rest on nothing (M043), the model says nothing of 1 function (M044); agree: 9 comparisons, 9 hold, 0 findings
```

A row of an evals test that the claims do not settle is a hint
([A031](codes/A031.md)), counted before the findings: `7 hold, 2 left to
the system, 0 findings`.

`explain` lists the errors too, gives its verdicts on the rest, and ends with
exit code 1. `generate` refuses the model. The other commands say how
many there are, and answer their question.

The closing line counts the promises (ensures) that rest on no evals
test at all, the evidence closest to what a promise says
([chapter 5](5-ties-and-evidence.md#strength-fragile-firm-strong)).

## explain

Reads the evidence and gives each statement of the model a verdict,
with its numbers ([chapter 1](1-ideas.md#verdicts)), then a summary:

```text
explain: 20 propositions, 11 explained, 1 assumed, 7 contradicted, 1 unsupported (1 waiting on a review); 0 findings, 0 hints, 1 reviews asked
```

A promise that is explained also shows its strength, and its weakest
piece. Here `divides` without Ana's wrong run, which contradicts `spec`
and so the promise, and its link reviewed:

```text
explained fragile calc::divides 0.50 (b 0.00, d 0.00, u 1.00: 2 for, 0 against, given `calc::inputs`, test:tests::div_by_two, human:bo, fragile: its weakest piece is `calc::inputs`, 0.50)
```

"Waiting on a review" counts the unsupported statements that lack only
the review of a link: reviewing the links asked for turns them into
explained.

After the verdicts, **the world**: each claim of an environment and each
require in words that a promise stands on, the least shown first, with
how many promises that is.

```text
the world: what promises stand on, the least shown first
  `calc::inputs` 0.50, under 1 promise
```

Before the summary, the reviews the model asks for, the links that the
most statements wait on first ([chapter 5](5-ties-and-evidence.md#what-explain-asks-you-to-review)).

Then the **model column**: what `check` and `mc`, run by explain each
time, and the reviews of the model say of each claim, rule and ensure,
beside its system verdict, and the tests the model asks for, with a
summary of its own ([chapter 5](5-ties-and-evidence.md#the-model-and-the-system)):

```text
model: 40 statements, 31 proved, 2 true on the paths read, 1 contradicted, 3 reviewed, 3 unknown; 1 lent to the system; 12 tests asked
```

## asks

Every ask explain makes, none left out, by kind: the reviews the model
needs ([X012](codes/X012.md)), then the tests the model says to run on
the system so that the two are checked to match ([X017](codes/X017.md)
to [X020](codes/X020.md), [chapter 5](5-ties-and-evidence.md#the-model-and-the-system)).
It reads what explain reads and takes the same flags; it gives no
verdict, and counts the findings, which `mitra explain` shows.

```text
mitra asks model.mitra --code src --store evidence.mitra
== X012: a link, or what a checker says, no voice reviewed (1)

ask[X012]: Mitra takes that (calc::div::spec, calc::inputs) together give `calc::divides` as written, with no review: what rests on it is unsupported; review the link
 --> calc::divides
  = help: once reviewed, write in the store `review calc::divides from holds by "human:<name>" at "ada2ee";`

== X023: a promise that is not strong: what would make it stronger (1)

ask[X023]: the promise `calc::divides` is contradicted: no evals of its own measured on the system
 --> calc::divides
  = help: write a scenario and rest the promise on it:
        evals divides_scenarios {
            test div_runs {
                when let r = calc::div(6, 2);
                then r == 3;
            }
        }
        ensure divides: "div gives a / b rounded down, and 0 when b is 0" from (div::spec, inputs, divides_scenarios);

asks: 2 (1 X012, 1 X023); not shown here: 0 findings of explain, 0 of reading the code and the report (`mitra explain` shows them)
ladder: clean, tested, consistent: 7 contradicted in the system and 0 in the model, cases 0/0, reviewed 0/1, strong 0/1 (stands on tested; next: consistent)
```

Explain shows at most `[explain] asks` of the tests (20); `mitra asks`
shows them all. Both end with the ladder
([chapter 5](5-ties-and-evidence.md#the-ladder)).

## blame

When evidence and model conflict, lists **diagnoses**: sets of
statements that, if dropped, leave no conflict. The most doubtful
first.

```text
diagnosis 1 (doubt 0.33): drop measurements::3 (human:ana, saw calc::div::q = 4)
```

- **Doubt** is the chance that what is dropped is wrong, `1 −` its
  [confidence](1-ideas.md#trust-numbers): 0.50 for what only the model
  says, such as a link no one reviewed, 0.33 for one run, one review, or a
  tie one other run agrees with.
- Several mistakes in one diagnosis multiply. A statement and the review of
  it are one mistake, counted once.
- Of two as doubtful, the one with the link nearest the promise that
  failed comes first.
- A claim can be wrong too: it is a suspect where something says that very
  claim is false. When only a promise above it failed, the link between
  them is the suspect, and the claim is held.

## mc

The model checker. Each
function with a body and claims is run with its inputs free and each
result of a function with no body unknown: a branch on an unknown splits
the run, one path per case (every case of a truth, an enum or a short
sequence; sample numbers and texts). The promises of the functions with
no body (their claims) rule paths out. Each claim gets a verdict:

```text
Notes::save::writes_once: holds on every path
Notes::save::wrote: fails
finding[A024]: claim `wrote` is false on 1 of 3 paths; the first: given Disk::exists("notes.txt") -> false, Disk::write("notes.txt", "") -> false when Notes::save("") then 1
```

"Holds on the paths read" means some path took a sample, or the budget
of runs was reached: not shown. A failing path is written as a row,
ready to paste. `--fn` reads one function. `--step F` runs
`F(state, event) -> state` over `--depth` free events from `--init G`
(or a free state): the interleavings of the events. A step function
the model names (`steps from`) is read so with no flag. Each path also
records its **case**: the way the function went through its own `if`s
and `match`es, which explain matches with measured runs.

A function with no body has no run, so `mc` names each one, and what it
could check of it:

```text
Shop::price: no body: no result keeps its claims at `Shop::price(n)`
Shop::cap: no body: some result keeps its claims at each of the 4 inputs tried
Clock::now: no body: nothing to check, the model says nothing of what it gives
finding[A032]: nothing `Shop::price(n)` can give keeps these together: `Shop::cap::small`, `Shop::price::high`, `Shop::price::low`
```

Its claims are read against each other and against all the model says
of the functions they call: claims, bodies, facts and ranges. When no
result keeps them all, no code can: [A032](codes/A032.md). The search is
of small inputs, so finding none is no proof that there is none. "Not
told" means that no result tried keeps the claims, and that nothing
shows there is none: numbers are only sampled. A claim about the
calls a run makes (`at most 1 …`) is not read here.

## search

Runs each fact and each row of a test with the results of the
functions with no body unknown (`--keep-givens`: as the rows give them),
and reads the claims of each body the run passes. A claim that breaks on
some results no promise rules out is [A025](codes/A025.md): the promise
it needs, said of what the claim read. When one number decides, the
bound, checked by running the row again with it as a promise. The run
itself is read so too: what it needs to have a value.

## trace

Runs each fact and each row of a test, with its `given`s, and prints its calls
One line a call, in the order the calls began, indented under
the call that made it; first, where the call is written (for the
row's own call, where its function is). `(given)`
marks a function with no body, its result taken from the row; a call
with no value says why. A value shown before is named by where it was
shown, `m: = #0.m`, when that is shorter. `--fn` runs only that
function's facts.

```text
Shop::total::fact 0
shop.mitra:2:5   #0 Shop::total(n: 7) -> t: 23
shop.mitra:2:42     #1 Shop::price(n: 7) -> p: 21
shop.mitra:2:57     #2 Shop::price(n: 7) -> p: 21
shop.mitra:2:53     #3 Shop::tax(p: 21) -> x: 2
gave 23
```

A claim reads the same calls as a value: `calls(Shop::price)` is the
list of its calls, each `(at, ended, takes, gives)`. `at` is its number
in the run (`#1`), `ended` how many calls had begun when it returned, so
the calls it made are those with an `at` between the two. `takes` holds
its inputs by name, `gives` its result:

```text
claim priced: calls(Shop::price).all { c -> c.gives == c.takes.n * 3 };
```

Where a call is written stays out of the value: a claim reading line
numbers would break on every edit. `#2` began before `#3`: `tax`'s
argument, `price(n)`, is computed first.

## diff

What two runs of `mitra explain … --json FILE` say apart. It reads the
two files alone, so they may come from anywhere: two versions of the
project, two machines.

```text
$ mitra explain model.mitra --code src --json before.json
$ mitra explain model.mitra --code src --json after.json
$ mitra diff before.json after.json
altered  Timer::left::within
    was: claim within: l <= d;
    now: claim within: 0 <= l;
    system: explained -> contradicted

diff: 0 added, 1 altered, 0 removed; 1 verdicts moved
```

Each piece of the model is told on its own: records, functions, claims,
rules, ensures and requires, by path, as `added`, `altered`, `removed`,
or `same` when only its verdict moved. `system:` is the verdict on the
system, a promise's with its strength. The exit code is 0 whatever
differs, 2 when a file is not one `explain --json` wrote.

## Plugins

`mitra NAME …`, for a NAME that is no command above, runs the program
`mitra-NAME` with the rest of the line, as Cargo does. It is looked for
beside `mitra`, then on `PATH`, and finds in the environment variable
`MITRA` the path of the `mitra` that ran it. Its exit code is kept. A
plugin builds on what `mitra` prints and writes, and `mitra` knows
nothing of it.

`mitra git REV MODEL …` is one (`crates/mitra-git`). It explains the
model as it was at a git revision and as it is now, and prints the
`diff`:

```text
$ mitra git main model.mitra --code src
```

What follows the model goes to `explain`, both times. REV is checked out
in a folder of its own, deleted at the end; the working folder is not
touched. The tests run at both, unless `--no-test` says not to.

## ties

How well the code and the model are tied, both ways: good alignment is
a high density of ties each way. It reads the model, the code's
`// mitra: implements` comments and the store's `tie` lines, and runs no
test.

```text
ties: 3 (1 from code comments, 2 from the store)
model to code: 3 of 4 items tied (75%)
code to model: 2 of 3 items tied (67%) (public items; --all for every item)

untied in the model (1), by part:
  calc: function half

untied in the code (1), by file:
  src/lib.rs: 1 of 3 untied
    fn mul

ties to nothing (1):
finding[R015]: `calc::half` is tied to `src/lib.rs/halve`, and `src/lib.rs` has no item there
 --> evidence.mitra:3
```

- **Model items** are its records, enums and functions, not std's. A
  part tied whole ties what it holds.
- **Code items** are the `fn`, `struct`, `enum`, `trait` and `type`
  written `pub`; `--all` adds the private ones. A test, and what is
  under `#[cfg(test)]`, is evidence, not counted; a `const` or `static`
  is a value, not counted. An item inside a tied `mod`, `impl` or file
  is tied by it.
- **Ties to nothing** are R015 (the store's) and R002 (a comment's): they
  tie nothing, and count nothing.

`--missing` lists the ties to write: for each item of the model no tie
reaches, the item of the code of its name, its line, and the comment to
write above it. A part whose code is a type of its name is tied whole,
one comment for all it holds. Names only show where to look: nothing is
tied until the comment is written.

```text
missing ties: 2 to write, reaching 3 untied items of the model
  src/lib.rs:1  fn half
    // mitra: implements Calc::half
  src/lib.rs:3  struct Money (the part whole: its 2 untied items)
    // mitra: implements Money

no code of their name (1): write it, or tie it by hand
  Calc::twice: no fn `twice` in the code read
```

## generate

How each function of the model becomes code, by its shape alone.
`--plan` prints the plan; `--out DIR` writes the program (below).

```text
compile   Wc::main          the entry; world: Terminal
compile   Wc::run           world: Stdio::read_all, Stdio::write, Stdio::write_error
compile   Wc::lines         claims: counted to test
generate  Wc::shown         against 0 claims, 4 facts, 0 laws, 0 evals tests
test      Wc::two_lines     a test of an evals block

prove: 1 claims, 0 proven (0 assuming the claims of what they call), 0 refuted, 1 to test on the code

plan: entry `Wc::main`; 2 compile, 2 generate, 0 link, 0 world, 3 test; 0 refused
```

- **compile**: a body; Mitra writes its code. Each `_` in it is a
  function of its own, to generate. `world` lists what the body does to
  the outside world: the environments it calls or picks, and the
  contracts that bound what it is given.
- **generate**: an opaque function no tie names, or a `_`; its code is
  generated and judged against its claims, its facts, the laws of the
  contracts it fulfils and the tests of evals blocks that call it. With
  none of these it is refused (G002).
- **link**: an opaque function a tie names (`--code`, `--store`): the
  code is the user's own.
- **world**: a function of an environment.
- **test**: a test of an `evals` block.

**Prove.** Each claim of a body to compile is read by Mitra's own
kernel, as `check` reads it: **proven** for every input, maybe *assuming*
the claims of the opaque functions the body calls (they hold of what is
generated or linked only as far as its tests show); **refuted**, and the
body is refused (G003); or not decided, and the claim is a test to run on
the compiled code (every claim and fact of a compiled body is run on it,
see below). A claim of a function to generate is always a test of
the code generated for it.

The entry is `main` ([chapter 7](7-contracts-and-use.md#a-program-main-and-its-input-and-output));
a model with none is a library. A body to compile that holds a form that
only judges a run (`calls(f)`, a route) is refused (G001). The exit code
is 1 when anything is refused.

**The gates.** Before anything is written, `generate` runs what
`check`, `mc` and `search` run. A contradiction in the model blocks the
writing, and nothing is written: a body breaking a claim or a fact
(A001, A002), a fact breaking a claim (A003), claims no value keeps
(A004), a law broken (A005), a fact the model does not give (A006), a
loop that never ends (A013), a fact a callee's claims refuse (A017), a
given breaking its function's claim (A018), a route broken (A023), a
path of `mc` breaking a claim (A024), a body with no value at some
inputs, an overflow no claim reads (A030). A claim `mc` reads on every path
is **checked**. What is only undecided blocks nothing, and is tested on
the code. So is a promise a callee must give and no claim states (A025,
or an `mc` path that breaks a claim only through a result of a function
with no body): a **need**, tested on that function's code.

**Write the crate.** `--out DIR` writes a Rust crate as Cargo lays one
out, on the `mitra-std` crate (std's contracts as traits, its
environments on the real world): `src/lib.rs`, a library of every part,
and a program for each `main`, `src/bin/NAME.rs`, that calls it. `cargo
build` in `DIR` builds them. Like `cargo build`, every program is
written unless `--bin NAME` names one; `--lib` writes the library alone.

```text
$ mitra generate examples/wc/wc.mitra --code examples/wc/hand --out /tmp/wc
generate: wrote /tmp/wc: the rlib library `wc` and the program `wc` (3 compiled, 1 linked, 0 generated: 0 locked, 0 to write, 0 failed their check)
linked  Wc::shown: your code keeps its 4 facts and 0 claims
```

- The crate takes the name of the project's folder, or `[generate]
  name` in `mitra.toml`. A program is named after its part's path
  (`Cli` is `cli`); with one `main`, after the crate.
- The crate written is named by `[generate] name`; else after the
  root's folder, with `-generated` when that is the name of the crate
  your tied code is in.
- The library is a Rust one (`rlib`); `[generate] library =
  "staticlib"` or `"cdylib"` makes it a static or dynamic one too.
- What Mitra writes is tied to the model as code by hand is: each
  record, enum, contract and function it writes (compiled, generated or
  overridden) has `// mitra: implements PATH` above it, so `mitra ties`
  and `mitra explain --code DIR` read the generated crate as the system.
  Your linked code keeps its own ties. Generate itself reads no tie from
  a file it wrote (its first line `// Written by \`mitra generate\``).
- A function compiled on a type of your code can be overridden too: its
  body, the oracle, is then a trait of tests only (`GateOracle`), since
  the crate written can add no `impl` of its own to your type.
- On a type of your code, a method of the model is called through its
  trait (`<Gate as GateModel>::open(self)`): an inherent method of yours
  of the same name, which Rust picks first, is never called in its place.
- `DIR/Cargo.toml` names each crate on a path (mitra-std, the crate
  your tied code is in) by its path from `DIR`, and `generate.lock`
  locks it by its text without those paths: the crate written and its
  lock read the same wherever the folder is checked out.
- `[generate.attributes]` gives one type or one field written Rust
  attributes: `"Versioned::intent" = ["serde(flatten)"]`,
  `"Intent" = ["derive(Default)"]` (on that type only, as `Default` is
  for a record and no enum). It says how the wire looks, not what the
  system promises. A secret that must never leave the server is the
  model's: what leaves is a view record with no field for it, made by a
  function whose claim says where each field shown comes from
  (examples/view). A key naming nothing the crate writes refuses (G014).
- `[generate.crates.KEY]` adds a crate written from another model of the
  root (`model`, `out`, and `name`, `library`): `mitra generate MODEL
  --out DIR` writes the default crate, then each listed one, with the
  run's `--continue`, `--clean`, `--code` and `--store`, and ends as the
  worst of them (1, then 3, then 0). Each has its own work folder,
  `.mitra/generate-KEY`; `--crate KEY` writes that crate alone (`--out`
  defaults to its `out`).
- A crate is built on each listed crate it shares a part with: the same
  part, read from the same file, whether or not its model includes the
  other's own file. It takes that crate's types and functions (`pub use`)
  and writes neither again, tied code of yours on that crate's types fits
  it, and nothing accepted there is a task here (examples/shared). It
  still writes what it adds to a part. So the crates are written in the
  order of mitra.toml, a crate whose model includes another's file always
  after that one, and the crate of `--out` last. While a function of a
  crate it is built on is to write, it waits, and says so (exit 3): write
  that one's tasks and run `--continue`.
- A crate given a `[generate.crates.KEY]` it did not have before works in
  another folder: move its accepted answers with it,
  `git mv .mitra/generate/bodies .mitra/generate-KEY/bodies`, or they
  are asked again.
- `[generate] derives` lists derive macros every record and enum written
  takes besides Mitra's own: `["serde::Serialize", "serde::Deserialize"]`.
  A macro of another crate (the part before `::`) needs that crate in
  `[dependencies]`, not refused (G013); `Cargo.toml` then has it with its
  `derive` feature, and serde's turns on mitra-std's `serde` feature
  (`BigInt`, `Exit`).
- The facts and claims of each function are tests of the Rust that keeps
  them: of one to generate (`mitra_facts`), of your linked code
  (`mitra_links`), and of one compiled from its body (`mitra_compiled`),
  run once every function is written. A claim is tested at up to 64
  points of what the function takes: none that breaks a claim of a record
  it holds, none where the model's body gives no value, and none where a
  run would act on the world. One that fails on compiled code is
  [G015](codes/G015.md): a function it calls differs from the model, or
  Mitra wrote it wrong. Those not run are listed in
  `.mitra/generate/compiled.md`, with why.
- Each of these tests, and each test of an evals block, prints what it
  saw, `mitra: given …` and `mitra: row …`, its values written as the
  model writes them. So the crate written is evidence: `mitra explain
  --code DIR` measures the cases of each claim on it.
- `[generate] observe = true` gives the crate a feature `observe`: under
  it, every type it writes has `mitra::Observe`, and a crate built on it
  can `check_eq!` them. Its `Cargo.toml` turns it on for tests only:
  `[dev-dependencies] gates = { path = "generated", features = ["observe"] }`
  ([examples/built-on](../../examples/built-on/Cargo.toml)).
- `[generate] prove = true` asks [Verus](https://github.com/verus-lang/verus)
  to prove claims for every input: see **Proved by Verus** below.
- An evals block that plays an environment `live` is played by the tests
  of the crate that holds that environment, often yours, built on the
  one written: `mitra explain` reads its rows there. Generate says so,
  and writes no test for it. A tie on code compiled for tests only
  (`#[cfg(test)]`, `tests/`) links nothing: the crate written never
  depends on your tests, nor on your crate because of them.
- A part is a struct, a contract a trait, a body a Rust function that
  gives the same result (integers are `BigInt`, checked).
- A length is read as Rust's own `usize` where it is compared with
  another length or a small whole number (`xs.is_empty()`, `xs.len() <
  ys.len()`), narrowed (`i64::try_from(xs.len())`), or is a place
  (`xs[xs.len() - 1]`). Anywhere else it is a `BigInt`, as an `integer`.
- A record or enum of the model derives `Copy` when every value it
  holds is `Copy`, and `Eq` when every value is `Eq` (none of your
  types): a `Copy` value is read where it is, never cloned.
- A value a fold carries is moved from one step to the next, not
  cloned, when the step takes it once; `fold(f: None) { x -> if p {
  Some(x) } else { f } }` (the last item such that `p`) is written
  `xs.iter().rev().find(|x| p).cloned()`.
- The crate has no crate-wide `allow`. It imports mitra-std's items by
  name, those only its tests use under `#[cfg(test)]`. The allows left
  are on one item each, with why: the test modules and the
  `generated` modules, named by task id (`wc__lines`), and the bodies
  of overridden functions, compiled for tests only.
- `src/lib.rs` is formatted with the configuration of the crate it is
  in (`DIR`, or the work crate under the root), as `cargo fmt --check`
  reads it there.
- A function of the model takes a list, a text or a record lent
  (`xs: &Vec<T>`, `t: &String`), the code written for its task too:
  a call copies none of them. Numbers, `bool`, enums and tuples are
  given. A function a contract asks takes what the contract says.
- A linked function, record or enum is the user's own code: through its
  crate when the code is in a crate's library (the crate written
  depends on it), else taken in where it is (`#[path]`). Code of a
  program (`src/main.rs`, `src/bin/`) cannot be called by another
  program: generate writes it, a task, and says so in a note.
- The user's code is called as it is written: what it takes by
  reference (`&str`, `&[T]`, `&self`) is lent, and a plain tuple it
  gives is the model's labelled one. The model's own functions of a
  part tied to the user's type are a trait, `NameModel`, implemented
  for it (Rust gives no new methods to another crate's type).
- A contract tied to the user's trait is that trait (`pub use`). A
  function of a tied part, an environment's too, is found in the part's
  code, in an `impl` of the type or of a trait for it (`impl Network for
  Internet`): the user's impl is used, not written again.
  A method of the user's trait called on a value bound by it
  (`fn ping<N: Network>(net: N)`) is lent what the trait takes by
  reference, as a function of the user's code is.
- A std type tied to the user's own (`// mitra: implements Exit` above
  the user's `enum Exit`) is the user's in the crate written, in place
  of mitra-std's, its shape checked as any tie; a program's `main` reads
  its variants. With no tie, mitra-std's.
- A function linked through its part's tie whose code has no function
  of its name is to generate, and said.
- A function to generate is a task (below).
- A function, or its part, tied to a file that is no Rust (a checker's,
  `deploy/compose.yaml`) is neither compiled nor generated: what it
  gives is the file's, judged by its checker; a compiled body that calls
  it is refused (G004).
- A function whose tie points to no function Mitra can call as the
  model's (a method `fn run(&self, …)` where the model's `run` takes no
  `self`, or nothing read) is to generate, said in a note.
- A record whose fields the model leaves open (`record;`, or `..` after
  those it states, which the type then holds, public) is a type to
  write, a task too; when your code has an untied type of its name, a
  note gives the tie to write so that yours is used: the agent writes the struct (with `Clone`, `Debug`,
  `PartialEq`), the library takes it in (`pub use generated::ID::Name`).
  An environment's functions tied to no code are tasks as any other.
- A form the emitter does not write yet is refused (G004), and nothing
  is written.

**Generate: tasks for an agent.** Mitra writes no code that a model of
language would write, and holds none. Each function to generate is a
task for the agents of the harness that runs `mitra generate` (Claude
Code, a factory, a person): `generate --out DIR` writes the tasks and
exits with 3, work left; the agents write the code; `generate --out DIR
--continue` checks it. The state is on disk: an agent that stops
halfway loses nothing, the tasks are apart and can be written at once,
and the same command is run again until it exits with 0.

```text
$ mitra generate wc.mitra --out gen
task    Wc::lines: to write, .mitra/generate/tasks/wc__lines.md
task    Wc::shown: to write, .mitra/generate/tasks/wc__shown.md
generate: wrote gen: the rlib library `wc` and the program `wc` (2 compiled, 0 linked, 2 generated: 0 locked, 2 to write, 0 failed their check)
generate: 2 tasks left: write the code each of .mitra/generate/tasks asks, then run `mitra generate wc.mitra --out gen --continue`
```

**A body in Mitra, or Rust.** A task is answered by a body in Mitra or
by Rust. It asks one first, and says why: a body in Mitra for a
function of a subject (Mitra checks it in the model, its claims proved
where it can, before any Rust is written); Rust for a function of an
environment, a generic one, or one whose part is tied to the user's
code. The other form is allowed when its file says why, on a line
`// why: …`. A body in Mitra, once written, is the answer: the Rust file
is not read while it holds one.

A body in Mitra is checked in the **work model**: a copy of the user's
model with the bodies written in (the user's model is never written
to). Every check `generate` runs is run on it: the body against its
facts and claims (A001, A002, G003, ...), what calls it, the model
checker and search, and whether the Rust emitter writes it (G004). What
holds is compiled like any body. What fails is the task again, with the
findings, and the function stays to generate.

The work is in a folder of its own, `.mitra/generate/` at the project's
root, as Cargo's is in `target/`: never committed (it holds a
`.gitignore`), and deleting it loses nothing accepted. A function's id
is its path in snake case (`Wc::lines` is `wc__lines`). The work folder
holds:

- `bodies/ID.mitra`, the body in Mitra the agent may write: the
  function's signature as the model writes it, its body `_` until
  written. The model's `where` (facts and claims) is kept as it is.

- `crate/`, the crate the agents write in. `crate/src/generated/ID.rs`
  is the file of one function: a free function whose signature Mitra
  wrote (its part's value first, `this: &Part`, when it takes `self`),
  its body a `todo!("mitra generate: …")` until written. Everything of
  the crate is in scope; `src/lib.rs` calls it.
- `tasks/ID.md`, the task: the file to write and the command to run
  once written, the signature, the model's text of the function (its
  comment, its signature, its `where`) and where it is, its claims, the
  facts and claims its Rust is tested on (each a test: a fact
  `mitra_facts::ID__N`, a claim `mitra_facts::ID__claim_NAME` read at
  points of what the function takes, its edges and a few within, at most
  64; a record or enum deeper than the points go takes its least value,
  every field false, 0, empty or the first variant), and those not run yet with why (a fact with givens or calls in
  `then`, `_` or `#a`; a claim of a function taking `self`, shown `by` a
  proof form, or holding a form the emitter does not write; anything of
  a generic function). After a failed check, what failed: each Rust error
  in its file, each fact that does not hold (`left` what the code gives,
  `right` what the model says), each claim with the point it is false at.
- `tasks/status.json`, for a harness: `state` (`pending`, `done` or
  `refused`), `continue` (the command line), and each task's `function`,
  `id` (`Cargo.toml` for its task), `state` (`pending`, `failed`, `held` or `locked`), `asks` (the form
  asked first, `mitra` or `rust`), `attempts`, `file` (the Rust),
  `mitra_file`, `task` (`null` once accepted) and how many `errors`.
- `tasks/README.md`: the loop, for an agent that opens the folder.
- `model/`: the work model, as the run read it: the user's model with
  the bodies accepted written in.
- `state`: the crate written, and each task's hash of its model, state
  and attempts.

`--continue` (and any run after the first) checks every file of the work
crate that no longer holds its `todo!`: it must keep its signature and
leave no `todo!` or `unimplemented!`; then the toolchain's `build`
(`cargo build`) builds the work crate, its `checks` (`cargo clippy`,
`cargo fmt --check` by default) hold the code to the project's rules, and
its `test` (`cargo test`) runs the facts and claims of each written
function. What a check says of an agent's file fails that function, with
what it said, as a build error does. What it says of the code Mitra
wrote (`src/lib.rs`, the programs, the stubs) is
[G012](codes/G012.md): Mitra writes its code formatted by the
toolchain's `format` and is held to the same checks. What it says of
your code the crate builds where it is (a module tied by `#[path]`) is
said, as a note: yours to fix. A crate with no task is built and checked
the same way. What
passes is **accepted**: copied to the crate written,
`DIR/src/generated/ID.rs`, and locked in `DIR/generate.lock` with the hash
of its model and of its code. A body in Mitra accepted is compiled into
`src/lib.rs`, and kept in `DIR/model/ID.mitra` (to take it into the
model, write that body in the function) and in the lock. All of `DIR` is
committed: only checked code reaches it. What fails is a task again, its attempt counted. Until a
function is accepted, its file in `DIR` holds the `todo!`, so `DIR`
always builds.

**A fault holds back only its function.** The check builds a copy of
the work crate, `.mitra/generate/check/`, never the agents' files
themselves. A file that does not build is that function's task again,
and in the copy it is put back to its stub: the rest is built and tested
without it, and what passes is locked in the same run. An error where no
agent writes is first traced to the code that causes it (the copy is
built with half the files, then half of those), then, if the crate does
not build even with every file a stub, held to the function of
`src/lib.rs` it is in (G006): that function's body is put out in the
copy, the functions whose facts reach it are `held`, and every other
function is checked. A fact that fails on a function still to write
leaves its function to check on the next run, not failed.

**The lock.** Each line of `DIR/generate.lock` is `id path slice code
form`: `slice` is the hash of the function's text in the model (the
comment lines right above it, its signature, its body or `where` block
with its claims and facts) and of the Rust signature Mitra writes for
it; `code` is the hash of the code accepted. A change to either reopens
that function only. Reopened by its model, its code is kept with a
first line `// mitra generate: the model of this function changed: read
its task again, then take this line out`: the function is a task until
that line is gone, even when the code still builds and keeps its facts
(a tighter comment may ask other code). What the slice does not hold, the types it uses and
the functions it calls, is checked anyway: every run builds the crate
and runs every function's facts, and a function locked before that no
longer builds or keeps its facts is a task again, its lock line gone.

It is incremental, as Cargo and rustc are. When the model of a function
changes, its accepted code is checked first: still right, it stays
accepted; wrong, it is a task, the code in place and what failed in it.
`src/lib.rs` and the programs are written again each run: change the
model, not them.

| exit | means |
|------|-------|
| 0 | every function is written and accepted (or none is to generate) |
| 1 | refused: the model (G001-G004, a gate), the crate where no agent writes (G006, once no task is left to write), your code against the model (G007, G009-G011), the code against an evals test (G008), a check of the toolchain on the code Mitra wrote (G012), a derive of a crate mitra.toml does not allow (G013), a prover that did not run (G017); `--continue` with no run before for this `DIR` |
| 2 | a wrong command line |
| 3 | tasks left: write them, then run the `continue` command |

**Your linked code, tested.** Once every function is written, the facts
and claims of each function linked to your own code run as tests of it
(`mitra_links::` in `src/lib.rs`, claims at points of what the function
takes): `linked  Wc::shown: your code keeps its 4 facts and 0 claims`.
The tests call your code as it is written: what a function takes is
read from its signature where the tie points, `&str` or `&[T]` lent,
`&mut T` lent a copy to change, the rest given. A function not found
there is said (`note: the code of ... is not found`), its inputs given.
A function the model gives a body, tied to your code, is compiled from
the body, and your code must give what the body gives: a test reads
both at points of what it takes (lists among them with two records
alike but for their last field, so that which one a body keeps shows):
`linked  Backlog::effort: your code keeps its 1 facts and 0 claims, and
gives what the model's body gives`. Your code need not be written as
the body is; it must agree with it.
A test that fails is a disagreement between the code and the model: the
run is refused (G007), exit 1.

**Your code against the model, before anything is written.** The code
the crate will call is read first. A function of yours it calls (tied,
with a body in the model or none) must take what the model's takes: as
many inputs, `self` where the model has `self` (a method of yours may
take first what the model's function takes first: it is called as
`Failure::message(f)`), and each number of the same kind (`integer`
is no `i64`, `i64` no `BigInt`), else G009. A record or an enum tied to
your type must have its shape (R011, R012, as explain says); one tied to
a trait is G010 (a value of any type implementing it has no form yet);
one whose stated fields your struct keeps private is G011. Each refuses,
exit 1, nothing written: it is a disagreement of yours, not a fault of
the emitter. A type the crate writes from the model that your code has
untied is said in a note, with the tie to write.

**The world, played in tests.** A fact with givens, and each test of an
`evals` block, is a Rust test on a played world (`mitra_std::world`):
the environments its block stubs (`stub Terminal;`) or its givens name
answer as the givens say, in turn; a call no given fits fails the test,
naming the call; `then once …`, `never`, `exactly n`, `at least n`,
`at most n` count the calls made. Every call to an environment, std's
or the model's, asks the world first and runs its live code when the
test plays none: no signature changes, and a program's own `main` is
played as well. Facts with givens are checked with their function;
evals tests run on the whole crate once every function is written:
`evals   Wc::two_lines: its 1 rows hold on the code written, on the
world its block plays`, or G008, exit 1. A test that replays a
recording or plays live, or a row with a value not written in Rust yet,
is said in a note. A test of an evals block tied to a test of your code (`//
mitra: implements Timer::five` in its `#[cfg(test)]` module) is the
block's system side: your own `cargo test` runs it and explain reads its
rows. The crate never calls it; it runs the block's test from the model.

**The crates the code may use.** `[dependencies]` of mitra.toml lists
them (below): allowed, mandatory or refused; one not listed is refused.
Every task lists them. `Cargo.toml` of the work crate is a task too,
`tasks/Cargo.toml.md`: Mitra writes it (the library, the programs,
mitra-std, your crates, the mandatory crates), and the agent adapts it
for what the model does not say (a crate the code uses, its features,
build settings). When the model changes, Mitra writes its part again
and carries the agent's lines over. `--continue` holds it to the list:
a crate added must be listed, not refused, from the registry, at the
version listed; a refused crate anywhere Cargo resolves (`Cargo.lock`)
is refused too. While it breaks the list, the code is built on Mitra's
own `Cargo.toml`, and the task says what failed. Once no function is
left to write, a mandatory crate no function's code uses is that task's
failure. Accepted, it is `DIR/Cargo.toml`, locked as `Cargo.toml`.

`--clean` starts again from nothing: it deletes the work folder and
`DIR` (only a `DIR` that holds a `generate.lock`), and every function is
a task again. Deleting the work folder alone keeps everything accepted.

**Overrides.** A function with a body is compiled: Mitra writes its
Rust. Any such function can be overridden instead, its code written by
an agent or by you, as a task: Rust a person would write (idiom, speed,
a crate's API). Its body stays the model's answer, the oracle: the
body is compiled for tests only (`NAME__model`), and the code written
must give what it gives (`mitra_facts::ID__body`, at points of what it
takes, two entries sharing a key among them), keep its facts and
claims, and pass the evals that reach it.

**Proved by Verus.** With `prove = true`, each claim Verus can read of a
function compiled from its body is written on the Rust, as what the
function ensures:

```rust
// mitra: implements Lists::last_or
#[verus_spec(n => ensures
    xs@.len() != 0 || n == other, // claim `nothing`
    xs@.len() == 0 || n == xs@[xs@.len() - 1], // claim `last`
)]
pub fn last_or(xs: &[i64], other: i64) -> i64 {
```

An ordinary build ignores these lines. Once every function is written and
its tests pass, generate runs `[toolchain.rust] prove` on the crate and
says, for each function, `proved  Lists::last_or: `nothing`, `last`, for
every input`.

- Verus reads truths, machine integers, bytes, enums, tuples and records of
  those, lists of them, and `Option` and `Result` of them. A claim may use
  `integer`, `xs.len()`, `xs.all`, `xs.any`, `match`, and call functions
  that have a body: that body is written for Verus too, as a `spec fn`.
- Left out: a function with a loop (`fold`, `until`), one that calls
  itself, texts, `rational`, code an agent or you wrote, environments, and
  claims that compute on machine integers (`n + 1`: write
  `n as integer + 1`). `.mitra/generate/proofs.md` lists each claim left
  out, with why.
- A claim Verus does not prove is a warning,
  [G016](codes/G016.md), with what Verus says. It does not refuse the
  crate, nor count against the claim: Verus may lack a hint. A function
  whose proof stands on one not proved is said so, and not proved either.
- One fact is stated and not proved, where a length is narrowed
  (`i64::narrow(xs.len())`): no list of Rust is longer than `isize::MAX`
  bytes.
- Verus is installed apart. Its library, `vstd`, is a dependency of the
  crate, so mitra.toml lists it, at the version of your Verus. Without
  either, [G017](codes/G017.md).
- `mitra explain`, `asks` and `blame` put the crate to Verus again, as they
  run its tests, when `--code` reads it: see
  [chapter 5](5-ties-and-evidence.md#proofs-of-the-code).
  `DIR/generate.lock` keeps what Verus was asked.

What Mitra compiles is evidence too: once every function is written and
its tests pass, `DIR/generate.lock` keeps each function compiled
(`compiled PATH HASH` lines, under the version of Mitra and the hash of
`src/lib.rs`), and explain takes the compiler's word that the code does
what the body does: see
[chapter 5](5-ties-and-evidence.md#code-mitra-compiled).

- Every run lists the functions compiled from their body, and the
  command that overrides each, in `.mitra/generate/compiled.md`.
- `--override PATH` overrides one (`--override Store::*` every one of
  a part); `--compile PATH` gives one back. `DIR/generate.lock` keeps
  which are overridden (`override PATH` lines): later runs, and
  `--continue`, need no flag.
- Its task (`tasks/ID.md`) gives the body, its claims, and the Rust
  Mitra compiles from it, to start from. Its code says why it is
  written on a line `// why: …`.
- Accepted, it is locked like any task: a change of the body checks it
  again, and reopens the task only if it then fails.
- A function whose compiled Rust fails a check of the toolchain is
  overridden by itself, the check's output in its task; a fault no
  function holds is still G012.
- `--plan --out DIR` shows the functions `DIR` overrides, each with its
  why: `compile  Store::find  overridden: found from the end`.

```text
$ mitra generate model.mitra --out gen --override Store::find
task    Store::find: to write, .mitra/generate/tasks/store__find.md
generate: wrote gen: … (4 compiled, 0 linked, 1 generated, 1 of them overridden: 0 locked, 1 to write, 0 failed their check)
```


## mitra.toml

The project's root is the folder of `mitra.toml`, up from the model's
folder (else the git work tree, else the model's folder). The file holds each layer's settings, a section each; an empty
file only marks the root. Every key is optional, here at its default:

```toml
[model]                # what the model's arithmetic does
overflow = "fail"      # a machine integer past its range: "fail", "wrap" or "clamp"
division = "toward_zero" # where `/` on whole numbers rounds: "toward_zero" or "floor"
[parse]
depth = 2000           # how deep a text may nest; twice budget's depth when not said
[agree]
points = 64            # the most points tried per comparison, and the most values tried of one type (`--points` overrides it); explain reads it too, for an `all` in a claim at a measured point
splits = 4             # the most numbers bounds cut at zero
length = 3             # the longest sequence tried as a point
height = 3             # the tallest tree tried as a point
inlined = 10000        # the most nodes a claim grows to as the bodies of what it calls are written in; past it, the call is kept
[budget]               # how far one computation goes, in agree and explain
steps = 100000
depth = 1000
[explain]
rounds = 64            # rounds of judging
cases = 1024           # the most points an `all` or `any` is decided on
rests = 1024           # the most sets of evidence a rule combines, duplicates removed
runs = true            # run check and mc on the model for the model column; false turns it off
asks = 20              # the most tests the model asks for that explain shows; the others are counted (`mitra asks` shows all)
e2e = "advice"         # a test of an evals block never run on the system (X021): "advice", or "blocking" (exit code 3)
stores = []            # the stores read when no `--store` is given, from the root: ["evidence.mitra", "reviews.mitra"]
strength = "advice"    # a promise that is not strong (X023): "advice", or "blocking" (exit code 3)
[numbers]
base_rate = 0.5        # what a statement is expected to be with no evidence
prior_weight = 2.0     # what uncertainty weighs: evidence of the weight w is believed w / (w + prior_weight)
firm = 0.7             # a piece whose number is above is firm, and fragile up to it
strong = 0.85          # above, strong
[numbers.weights]      # what a piece of evidence weighs, by its kind
test = 1.0             # the tests that saw a claim kept, however many
review = 1.0           # one voice's review
eval = 2.0             # the evals run on the system, however many
proof = 10.0           # a checker's proof
compiler = 10.0        # Mitra's compiler, that the code it wrote does what the body does
[numbers.voices]       # what one voice weighs, whatever the kind (its kind's weight when not said; not `assumed:…`)
"human:ana" = 2.0
[blame]
diagnoses = 10         # the most diagnoses given
tries = 100000         # the most sets of suspects tried
[symbolic]             # mitra mc and mitra search, and step claims in check and explain
runs = 512             # the most runs, splits included
length = 2             # the longest sequence a path tries
shown = 3              # the most conditions a finding lists
depth = 3              # the events of a step function, and of mc --step (`--depth` overrides it)
spread = 0             # paths this many cases off the first run first; 0, depth first
reach = 64             # search tries ±4, ±8… up to ±2^reach for a value a claim holds at
order = "depth"        # which path runs next: "depth" or "breadth"
values = "near"        # a number at a split: "near" (the samples, and each number it is compared with, ±1) or "samples"
[toolchain.rust]       # the language's commands, each a program and its arguments
build = ["cargo", "build", "--lib"]                          # generate: builds the crate
test = ["cargo", "test", "--lib", "--no-fail-fast", "{filter}"]  # generate: its tests ({filter}: which)
checks = [["cargo", "clippy", "--lib", "--tests", "--", "-D", "warnings"], ["cargo", "fmt", "--check"]]  # generate: run after each build that passes
format = ["rustfmt", "--edition", "2021"]                    # generate: formats the code Mitra writes (standard input to output)
system = ["cargo", "test", "--no-fail-fast", "--", "--show-output"]  # explain, asks, blame: the system's tests, with no --report
prove = ["cargo", "verus", "focus", "--", "--output-json", "--time-expanded"]  # generate, with `prove = true`: proves the crate; Mitra reads its JSON
stack = 268435456                                            # generate: bytes of stack for each test thread of the code written (RUST_MIN_STACK, unless set); 0: the language's own
[generate]             # the crate `mitra generate --out` writes
name = "wc"            # its name; the project's folder when not said
library = "rlib"       # its library: "rlib", or also "staticlib" or "cdylib"
derives = []           # what every record and enum written derives too: ["serde::Serialize", "Hash"]; another crate's must be in [dependencies] (G013)
observe = false        # true: the crate has a feature `observe`, `mitra::Observe` on every type written, for the tests of the crates built on it
prove = false          # true: Verus proves the claims it can read on the Rust compiled; needs vstd in [dependencies] (G017)
[generate.attributes]   # Rust attributes, without `#[…]`, on one type or field written (G014 when it names none)
"Pairing::token_hash" = ["serde(skip_serializing)"]
"Intent" = ["derive(Default)"]
[generate.crates.rules] # another crate, from its own model, written first by the same command, and used by the one above where they share parts (`--crate rules` writes it alone)
model = "core/rules.mitra" # its model, from the root
out = "gen/rules"      # its folder, from the root
name = "wc-rules"      # its name (its key when not said); `library` and `prove` as above, each at its default when not said
[project]
language = "rust"      # the language the system is in, whose toolchain runs; only "rust" today
exclude = []           # what of the root's .mitra files is not read: lines as .gitignore writes them, ["experiments", "/old/*.mitra"]
[text]                 # the Unicode version `s.decoded()` reads letters by
unicode = "18.0.0"     # the grapheme decoder's own; another is refused
[dependencies]         # the crates the code `generate` writes may use; none when not said
axum = "0.7"           # allowed (the default), at this version
tokio = { version = "1", use = "mandatory" }   # in the build, and the code written must use it
openssl = { use = "refused" }                  # never in the build, at any depth
[checkers.compose]     # a command that judges tied files that are no Rust (chapter 5)
command = ["python3", "checks/compose.py", "{file}", "{place}", "{item}"]
files = ["*.yaml", "*.yml"]   # the tied files it judges, lines as .gitignore writes them
```

A crate `[dependencies]` does not list is refused.

The toolchain is the project's language's (`[project] language`): a
key not said keeps its default. Debug, release or another profile is
the commands' own: `build = ["cargo", "build", "--lib", "--release"]`.
When `build` and `test` build with different profiles, generate warns:
the code tested is not the code built. `test` must hold `{filter}`.

A count is a whole number, a weight is written with its point (`2.0`),
a choice is one of its words, in quotes.
A section, a key or a value Mitra does not take is
[P015](codes/P015.md), and nothing runs.

## `--json`

One JSON object, on one line, in place of reading the text (whose wording
may change). What is printed and the exit code stay the same. No file is
written, and one of a run before is deleted, when the model or a store
does not read (exit code 1). Of `mitra explain`:

| Key | Holds |
|---|---|
| `command`, `model` | `"explain"`, the model's file as given |
| `ladder` | `stands_on` and `next` (a rung's name, or `null`), `refused`, `tests` (`ran`, `failed`, `ignored`; `null` when none ran), `unproved` (functions Verus did not prove; `null` when it did not run), `contradicted` (`system`, `model`), and `cases`, `reviewed`, `strong`, each `done` of `all` |
| `counts` | `propositions`, `explained`, `assumed`, `waiting_on_review`, `contradicted`, `unsupported` |
| `statements` | what each piece of the model says: `at` (its path), `says` (its text) |
| `propositions` | each one's `at` (its path), `says` (as printed), `verdict`, `strength` (`null` when not explained), what it is `missing` (a promise's; else none), `confidence` in the verdict, `belief`, `disbelief`, `uncertainty` |
| `model_statements` | the model column: `at`, `verdict` (`proved`, `read`, `contradicted`, `reviewed`, `unknown`), `why`, `by`, `cases` (`done` of `all`, or `null`), `lent`, `compiled` |
| `errors` | `code`, `at`, `message` |
| `findings` | `code`, `message`, and `at` in the model or `file` and `line` |
| `hints` | `code`, `at`, `message` |
| `reviews_asked`, `tests_asked` | `code`, `at`, `message`, the `line` to write, `blocking` |

Of `mitra check`: `command`, `model`, `well_formed`, `comparisons`,
`hold`, `left_to_the_system`, `errors`, `findings`.

```text
$ mitra explain model.mitra --code . --json said.json
$ jq .ladder.cases said.json
{ "done": 33, "all": 33 }
```

## Exit codes

| Code | Meaning |
|---|---|
| 0 | done; findings and verdicts are answers, not faults |
| 1 | something is not well formed: the model, the evidence or `mitra.toml`; `check` and `explain` still read a model whose only errors are promises that rest on nothing (M043) and functions it says nothing of (M044) |
| 2 | a wrong command line, or a file that cannot be read |
| 3 | `explain` or `asks`: a blocking ask stands (`[explain] e2e` or `strength = "blocking"`) |
| 101 | a fault of Mitra itself (please report it), as Rust gives for a panic |

Messages are written as `rustc` writes them: `error[M005]` or
`finding[A007]`, a line, then where. Each code has a page in
[codes/](codes/README.md).
