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
    fn light() -> w: rational;
    ensure shines: "at least 200 W/m² at noon";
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

An ensure with no `from` (like `sun::shines`) rests on nothing in the
model: only evidence can hold it. A require in words is a hypothesis:
what rests on it is **assumed**, and the verdict says so, so a
hypothesis is never hidden. The `from` of an ensure is a link someone
should review: until then, what rests on it is assumed too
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

## Evaluations

An **evaluation** judges the system and its model together: it is never
part of the system's running code. Its record is one **entry** of a
dataset, and each **`test`** is a statement that must be true. From
[examples/evaluation/model.mitra](../../examples/evaluation/model.mitra),
a gate that screens messages, judged on labelled messages:

```mitra
evaluation Spotting {
    record { m: Message, truth: Verdict } from "labelled.values";

    test noise(self) -> ok: bool {
        self.m.text != "" || Gate::screen(self.m) == Verdict::Noise
    }

    test caught(runs: [Spotting]) -> ok: bool {
        let harmful = runs.fold(n: 0) { r -> if r.truth == Verdict::Malicious { n + 1 } else { n } };
        let hits = runs.fold(n: 0) { r -> if r.truth == Verdict::Malicious && Gate::screen(r.m) == Verdict::Malicious { n + 1 } else { n } };
        harmful > 0 && hits == harmful
    }
}
```

- A `test` gives `bool` and takes `self` (it runs on **each entry**),
  one sequence of the entries, `runs: [Spotting]` (it runs **once on
  all of them**, in order: a rate, a count), or nothing (it runs
  **once**, an integration test with no data). Anything else is `fn`: a
  helper, never required true ([M040](codes/M040.md)).
- The entries come after the record, with `from`: written in the model,
  `from [Spotting { … }, …];`, or a file of Mitra values, one per line,
  found from the evaluation's folder, `from "labelled.values";`. They
  are whole values, and at least one ([M043](codes/M043.md)).
- A file in another format is read by the system: the evaluation
  declares `fn from(place: [~char]) -> entries: [Spotting];`, opaque
  and tied to the code that reads it, and its **measured** output is the
  entries ([M044](codes/M044.md)). Only `explain` knows them.
- An ensure of any part may rest on a test: `ensure quiet: "…" from
  (Spotting::noise);`. No subject or environment calls into an
  evaluation ([M042](codes/M042.md)).

`check` runs each test on the model; `explain` judges it on the system
too ([chapter 5](5-ties-and-evidence.md#tests-of-an-evaluation)).

## Parts inside parts

A larger system is parts made of parts. From
[examples/language/parts.mitra](../../examples/language/parts.mitra):

```mitra
subject Home {
    require power: "the house has power";
    ensure comfortable: "the heater keeps the room near its target"
        from (Heater::follows, Sensor::accurate);

    environment Sensor {
        fn read() -> t: integer;
        ensure accurate: "reads the room within 1 degree";
    }
```

An outer part holds only parts, requires, ensures and end-to-end
examples (M028; their rows are in
[chapter 3](3-functions.md#examples-in-a-world)); its own work is done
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
            examples { (Heater { target: 20, on: false }, 18) -> Heater { target: 20, on: true } }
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
- each value written in a row: an example's inputs and output, what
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
        examples { (Heater { target: 20, on: true }) -> Heater { target: 20, on: false } }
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
        examples { (Taking { count: 2, by: 3 }, 1) -> 7 }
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
