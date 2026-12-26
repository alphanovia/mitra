# 2. Parts

A model is made of **parts**. A part is a piece of the system with a
name, what it needs, and what it promises.

## Subject and environment

- A **subject** is yours: you build it, you can change it.
- An **environment** is the world around it: you rely on it, you cannot
  change it.

From [examples/fall/fall.mitra](../../examples/fall/fall.mitra), a stone dropped from
a tower, in the light of the sun:

```mitra
environment sun {
    fn light() -> w: rational where {
        claim bright: w >= 200.0;
    }
    ensure shines: "at least 200 W/m² at noon" from (light::bright);
}
```

```mitra
subject stone {
    require light: sun::shines;
    require air: "still air";
```

## Require and ensure

- `require name: …;` is what a part **needs**. Either another part's
  ensure (`sun::shines`), or a hypothesis in words (`"still air"`).
- `ensure name: "…" from (…);` is what a part **promises**, and what
  the promise rests on: its claims, its requires.

```mitra
    ensure lands_slow: "lands slowly" from (speed::slow, drop::falls);
```

Every ensure says what gives it. One with no `from` rests on nothing:
it is only its sentence, no evidence can reach it through the model, and
whatever is built on it stands on words. That is an error,
[M043](codes/M043.md), which `check` and `explain` list before they go
on with the rest. A subject's function with neither a body nor a `where`
body is one too, [M044](codes/M044.md).

An environment is held to the same. The world cannot be proved, but what
you rely on can be claimed on its functions, as `light::bright` is, and
then measured by tests that call the real thing, or replay it
([evals](#evals-scenarios-in-given-when-then)).

A require in words is a hypothesis on the world: it is **assumed**, as is
a claim on what an environment's function gives, and what rests on it is
explained *given* it: the line says so, so a hypothesis is never hidden.
The `from` of an ensure is a link someone must review: until then, the
ensure is unsupported
([chapter 1](1-ideas.md#verdicts)).

Inside a part, a short path starts from the part: in `stone`,
`drop::falls` is `stone::drop::falls`. Anything else is written whole:
`sun::shines`.

## A claim of a part

A claim that relates several functions, and belongs to none, is a claim
of the part, beside its ensures. Its names are its own, with `all`. An
ensure names it in its `from`: the intention in the sentence, the
formula in the claim. From
[examples/language/quantifier.mitra](../../examples/language/quantifier.mitra):

```mitra
    claim same: all n: integer { double(n) == twice(n) };
    ensure alike: "doubling a number and taking it twice give the same" from (same);
```

## Parts inside parts

A larger system is parts made of parts. From
[examples/language/parts.mitra](../../examples/language/parts.mitra):

```mitra
subject Home {
    require power: "the house has power";
    ensure comfortable: "the heater keeps the room near its target"
        from (Heater::follows, Sensor::accurate);

    environment Sensor {
        fn room() -> t: integer;
        fn read() -> t: integer where {
            claim near: room() - 1 <= t && t <= room() + 1;
        }
        ensure accurate: "reads the room within 1 degree" from (read::near);
    }
```

An outer part holds only parts, requires, ensures and `evals` blocks,
its end to end scenarios (M028; see
[evals](#evals-scenarios-in-given-when-then)); its own work is done
by its inner parts. Its ensures
rest on its inner parts' ensures, or its own requires (M029).

A part whose inner parts are only data (a record or an enum, see
[below](#data-parts-written-short)) is not an outer part: it keeps its
functions, as a Rust module keeps its structs beside its functions.

```mitra
subject agree {
    subject record Settings { points: integer }
    fn defaults() -> s: Settings { Settings { points: 64 } }
}
```

### Names follow the blocks

A part inside another is named by its whole path: `Home::Heater`,
`agree::Settings`. Inside the model, a name alone is looked up in the
part where it is written, then in each part around it, out to the
model, as Swift's nested types are. In `Home`, `Heater` is
`Home::Heater`; elsewhere, write `Home::Heater`. `crate::Name` names a
part from the top.

Nothing hides another: a name alone found at two levels is P017, and
the whole path says which one.

```mitra
subject blame {
    subject record Settings { tries: integer }
    fn defaults() -> s: Settings { Settings { tries: 7 } }
}
subject settings {
    subject record Settings { blame: blame::Settings, quiet: bool }
}
```

Outside the model, in a store, a tie and what Mitra says, a path is
always whole: `review agree::Settings::Settings holds by "human:ana";`
(the record of the data part `agree::Settings` is at its own name,
`Settings`, inside it).

### The parts of a part, as an enum

A part that holds parts has an enum Mitra writes for it, `Parts`, with
one variant per inner part, by its own name, in the order written:
`Containers::Parts::Edge`. It names the parts themselves, not values
of them, so an aspect of the system (where each part runs, who may use
it) is said of the parts as they are, and follows them: add a part, and
a `match` that misses it is refused (P006). It holds the direct inner
parts only (`Containers::Webapp::Parts` for those of `Webapp`), is never
written back, and a part of the model named `Parts` takes its place.

```mitra
subject enum Container { Webapp, Worker }
subject Containers {
    subject Edge { fn up() -> b: bool { true } }
    subject Backlog { fn up() -> b: bool { true } }
}
subject Deploy {
    use Container;
    fn runs_in(p: Containers::Parts) -> c: Container {
        match p {
            Containers::Parts::Edge => Container::Webapp,
            Containers::Parts::Backlog => Container::Worker,
        }
    } where {
        fact (Containers::Parts::Edge) -> Container::Webapp;
    }
    claim placed: all p: Containers::Parts { runs_in(p) == Container::Webapp || p == Containers::Parts::Backlog };
}
```

## A part is a type

A part may hold one nameless `record { … }`: its data. The part is then
a type, named like the part.

```mitra
    subject Heater {
        record { target: integer, on: bool }

        fn decide(self, t: integer) -> h: Heater {
            Heater { on: t < self.target, ..self }
        } where {
            claim keeps_target: h.target == self.target;
            fact (Heater { target: 20, on: false }, 18) -> Heater { target: 20, on: true };
        }

        fn off(target: integer) -> h: Heater { Heater { target: target, on: false } }
```

- A function whose first parameter is a bare `self` is a **method**,
  called `h.decide(18)`.
- Any other function is **static**, called `Heater::off(20)`.
- `Heater { on: …, ..self }` is a new `Heater` with `on` changed and the
  rest from `self`, as in Rust.

### Claims of a record

A record may say, in `where`, what each of its values holds, with
`self` the value:

```mitra
subject Span {
    record { lo: integer, hi: integer } where {
        claim ordered: self.lo <= self.hi;
    }
    fn width(self) -> w: integer { self.hi - self.lo } where {
        claim positive: w >= 0;
    }
}
```

Mitra checks such a claim wherever a value of the record enters the
model:

- what a function with a body gives, and each record a body makes on
  its way, as an argument or in a `let` (`Span { … }` or `Span { …, ..s }`),
  read under the `let`s and `if`s around it (A001 when the body breaks
  it, A007 when it cannot tell, or when the record is made of a name a
  `match` or a loop binds);
- each value written in a row: a fact's inputs and output, what
  `given` says the environment gave, the arguments of `when` and of the
  calls `then` lists (A012);
- each value a measurement holds: what the world gave, what a test gave
  or expected, what the system gave (X014).

A record inside another, in a sequence or in a variant, is checked as
well. Since every value is checked where it enters, a function that
takes a record counts on its claims: `positive` above holds because
`ordered` does.

## Data parts, written short

A part that only holds data is written in one line:

```mitra
subject record Point { x: rational, y: rational }
```

```mitra
subject enum Shape { Dot(Point), Square(rational) }
```

`subject record Point { … }` is the same as `subject Point { record { … } }`.

Every named type is a data part: a part never declares a named record
or enum inside it. A data part at the top of the model is read
anywhere, with no `use`; one inside a part is named like any part
([Names follow the blocks](#names-follow-the-blocks)). In a tie or a
store, its path is `Point::Point`: the part, then its type.

## Reopening a part

A part can be reopened, here or in another file, to add to it: same
kind, at most one record in all, no name given twice.

```mitra
subject Home::Heater {
    fn toggled(self) -> h: Heater { Heater { on: !self.on, ..self } } where {
        fact (Heater { target: 20, on: true }) -> Heater { target: 20, on: false };
    }
}
```

A file is not a part: a part may span files, and a file may hold many
parts.

## Kinds of names

Part names are `CamelCase` in new models (`Heater`); older models such
as `fall.mitra` use lowercase, which still reads. Built-in types are
lowercase (`integer`, `bool`).

A word the grammar uses is a keyword only where it uses it, as in Swift
and C#: anywhere else it is a name. A Rust struct with a field `by` is
modelled with a field `by`, and a parameter can be `from`:

```mitra
subject ledger {
    subject record Taking { count: integer, by: integer }
    fn weigh(t: Taking, from: integer) -> at: integer { t.count * t.by + from } where {
        fact (Taking { count: 2, by: 3 }, 1) -> 7;
    }
}
```

Only the words an expression can begin with are never names: `let`,
`if`, `else`, `match`, `true`, `false`, `all`, `any` and `crate`. A raw
name writes one anyway, as Rust does: `r#match`. A raw name also
writes a word where the grammar would read the keyword: after
`subject`, `record` is the short form of a data part, so a part named
`record` is `subject r#record { … }`.

A function of the model comes before a built-in of the same name: a
part with its own `fn within(a, b)`, or one that uses one, calls it with
`within(a, b)`, and the built-in `within(a, b, tolerance)` is not read
there.

## Evals: scenarios in given, when, then

An `evals` block, in a subject or an environment, holds scenarios. Each
`test` is a list of steps:

- `given F(args) -> v;` what the world answers, as in a row;
- `let x: T = v;` a value the scenario sets, written as a row writes
  values (`..`, `#a`, `_`);
- `let x = e;` and `when let x = e;` an expression, run in order;
- `then e;` a truth that must hold, or `then never F(_);`, `then once
  …`, `then exactly n …`, `then at most n …`, `then at least n …` for
  the calls the run makes;
- `name;` or `name(a, b);` a `context` of the block: its steps, each of
  its parameters replaced by what is passed.

A `background` is played before each test. A given of a test replaces
the background's or a context's on the same call. `test t for (a: A, b:
B) in [(…), (…)]` plays the test once per line.

```mitra
environment Clock {
    fn now() -> t: integer;
}

subject Timer {
    ensure late: "A timer rings the delay after the time it is set" from (timing);

    fn later(d: integer) -> t: integer { Clock::now() + d }

    evals timing {
        stub Clock;

        background {
            given Clock::now() -> 100;
        }
        context rings_after(r: integer, d: integer) {
            then r == 100 + d;
        }

        test five {
            when let t = Timer::later(5);
            rings_after(t, 5);
            then once Clock::now();
        }
        test table for (d: integer, want: integer) in [(1, 101), (2, 102), (3, 103)] {
            when let t = Timer::later(d);
            then t == want;
        }
        test clock_moved {
            given Clock::now() -> 7;
            when let t = Timer::later(1);
            then t == 8;
        }
    }
}
```

Each test is read as a function of the part, named after it: it takes
the table's parameters and the values `let x: T = v;` sets, runs the
steps, and gives one truth per `then` (`(true, true)` for two). Its
scenario is its rows, one per line of the table, each with the givens.
`mitra check` runs them on the model; a row that gives `false` somewhere
is A002, which shows which `then` failed by its place.

On the system, a test of the code plays each test, tied with
`// mitra: implements Timer::five`, and prints what the world gave and
the row of each call its `when`s make (`mitra::given!`,
`mitra::check_eq!`); explain reads the `then`s on what the system gave. A test is a
proposition: an ensure rests on it with `from (Timer::five)`, or on all
the tests of a block, in any file of the part, with `from (timing)`. It is explained when every
row of it was measured right, contradicted when one was measured wrong,
and is the evidence closest to a promise (X021 when never
measured, [chapter 5](5-ties-and-evidence.md#strength-fragile-firm-strong)).

### How the world is played: stub, replay, live

An `evals` block says, for each environment it reaches, how its tests
play it on the system, and so what a pass is worth:

- `stub Clock;` a stand-in answers what the givens say: the logic is
  right *if* the world answers so;
- `replay Binary from "recorded/refusals.values";` answers recorded from
  a run of the real world, one given per `;` in a data file of the
  project. They are the givens of every row, before the background, and
  the model plays them; one a scenario does not call is no finding;
- `live Binary;` the real world answers, now. The model has no value for
  it: a row that needs one is judged on the system alone, with no
  finding.

`mitra explain` says it beside the test's voice: `test:t on stubs`,
`test:t on replays`, `test:t live` (the weakest the block names). Only an
environment is played so (M040). A replay test played live by its
implementation checks the recording is still what the world says.

Not yet: a call that answers differently in turn (`-> a; b`), and a check
that a recording was written by a live run.
