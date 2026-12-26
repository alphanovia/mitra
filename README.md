<p align="center"><img src="docs/assets/mitra-logo.png" alt="Mitra: a yellow M with a green check mark" width="480"></p>

# Mitra

**Model as code, trust by evidence.**

Mitra is a small language for saying what a system should do, and a
tool that tells you how far the evidence you have supports it.

You write a *model*: the parts of your system, the functions they
expose, and the claims you make about them. You tie the model to your
code. Then Mitra reads your tests and reviews as *evidence* and answers
three questions:

| Command | Question |
|---|---|
| `mitra check` | Is the model coherent on its own? |
| `mitra explain` | Does the model explain what the tests saw? |
| `mitra blame` | When it does not, where should you look? |

A proof is one piece of evidence, and it is never required: it is a
checker's word, as a review is its reader's and a measurement its
test's. What raises trust is evidence that does not share its source: a
test and a proof and a reader who agree. Mitra says how much, with a
number.

A promise is as weak as the one piece all its evidence needs: someone
must have read that what it rests on covers its sentence, or it does
not stand at all. Then each other way to show it, a proof, a unit test,
a scenario of its own (an `evals` test run on the real system), a second
reader, takes it from **fragile** to **firm** to **strong**, and `mitra
asks` writes the next piece to add.

## The loop

Mitra is made for working in increments with a coding agent.

1. **Settle the spec** with your agent, as a model. `mitra check` tells
   you whether it is coherent: whether a function's facts break its
   own claims, whether two claims cannot both hold.
2. **Code the system and its tests** with your agent. `mitra explain`
   tells you whether the model explains the test results on the code.
3. **When something disagrees**, a bug, or a gap between the model and
   the code, `mitra blame` tells you where to look first.
4. **Settle the spec change** with your agent, and start the next
   increment.

## A taste

Every form the language reads today, in one model whose names only say
what each thing is ([examples/language/taste.mitra](examples/language/taste.mitra)):

```mitra
// A taste of every form Mitra reads today. Not a real system: each
// name says what kind of thing it is.

// Data parts, written short: a record, an enum, a tree.
subject record APoint { x: integer, y: integer }
subject enum AChoice { Nothing, One(integer), Two(integer, integer) }
subject enum ATree { Leaf, Node(ATree, integer, ATree) }
// A partial record: some fields stated, the rest only in the code.
subject record APartialRecord { stated: integer, .. }
// A record with no field stated.
subject record AnOpaqueThing { .. }
// An opaque record: its fields are not known at all.
environment record AnOpaqueRecord;

// A contract: what several functions promise alike, as a Rust trait.
contract AlwaysPositive {
    fn f(x: integer) -> y: integer;
    claim above(x: integer): AlwaysPositive::f(x) >= 1;
}

// A contract with methods and a type left to each part that fulfils
// it, and one that extends it.
contract AMeasure {
    type Unit;
    fn measure(self, u: Self::Unit) -> n: integer;
}
contract AWeight: AMeasure {
    fn weight(self, u: Self::Unit) -> w: integer;
    claim lighter(x: Self, u: Self::Unit): AWeight::weight(x, u) <= AMeasure::measure(x, u);
}

// The world around the system: relied on, never changed. Its
// functions are opaque: no body, only what is claimed of them.
environment NamedEnvironment {
    fn opaque_function(n: integer) -> m: integer where {
        claim positive: m >= 1;
    }
    fn opaque_effect(text: [~char]) -> done: ();
    ensure reliable: "the environment answers with one unit or more"
        from (opaque_function::positive);
}

// A part of the system you build.
subject NamedPartOfTheSystem {
    // What it needs: another part's ensure, or a hypothesis in words.
    require answers: NamedEnvironment::reliable;
    require hypothesis: "inputs are small whole numbers";

    // A part is a type when it holds one nameless record.
    record { count: integer, name: [~char] } where {
        claim not_negative: self.count >= 0;
    }

    use NamedEnvironment::opaque_function;

    // A full body: let, if, arithmetic. Claims and example rows.
    fn full_body(a: integer, b: integer) -> c: integer {
        let low = if a < b { a } else { b };
        let high = if a < b { b } else { a };
        high - low
    } where {
        claim distance: c >= 0;
        fact (6, 2) -> 4;
        fact (2, 6) -> 4;
        fact (3, 3) -> 0;
    }

    // A partial body: `_` is some value, not said which.
    fn partial_body(known: bool) -> c: AChoice {
        if known { AChoice::One(_) } else { AChoice::Nothing }
    } where {
        claim unknown_is_nothing: known || c == AChoice::Nothing;
        fact (true) -> AChoice::One(7);
        fact (false) -> AChoice::Nothing;
    }

    // A condition left unstated: `if _`.
    fn may_fail(text: [~char]) -> r: Result<[~char], integer> {
        if _ { Result::Ok(text) } else { Result::Err(_) }
    } where {
        claim kept: match r { Ok(t) => t == text, Err(_e) => true };
    }

    // A method (`self`) and a static function.
    fn bumped(self) -> p: NamedPartOfTheSystem {
        NamedPartOfTheSystem { count: self.count + 1, ..self }
    } where {
        claim grows: p.count == self.count + 1;
    }
    fn fresh(name: [~char]) -> p: NamedPartOfTheSystem {
        NamedPartOfTheSystem { count: 0, name: "part " ++ name }
    }

    // Calls to the environment, and rows that say what it gave.
    fn calls_the_world(n: integer) -> m: integer { opaque_function(n) + 1 } where {
        claim above_one: m >= 2;
        fact given NamedEnvironment::opaque_function(3) -> 5 when (3) then 6;
        fact given NamedEnvironment::opaque_function(_) -> 1 when (9) then 2;
    }

    // Scenarios: what the world answers, the steps, what must be true.
    // A promise rests on them: `ensure … from (calling)`.
    evals calling {
        stub NamedEnvironment;
        background {
            given NamedEnvironment::opaque_function(_) -> 1;
        }
        context above(m: integer, k: integer) {
            then m > k;
        }
        test answered {
            given NamedEnvironment::opaque_function(4) -> 2;
            when let m = NamedPartOfTheSystem::calls_the_world(4);
            then m == 3;
            then once NamedEnvironment::opaque_function(4);
        }
        test table for (n: integer, want: integer) in [(1, 2), (7, 2)] {
            when let m = NamedPartOfTheSystem::calls_the_world(n);
            then m == want;
            above(m, 1);
        }
    }

    // What a run does to the world, and claims about its calls.
    fn acts(text: [~char]) -> n: integer {
        NamedEnvironment::opaque_effect(text);
        text.len()
    } where {
        claim once: exactly 1 NamedEnvironment::opaque_effect(_);
        claim same_text: calls(NamedEnvironment::opaque_effect).all { c -> c.takes.text == text };
        fact when ("hi") then 2, NamedEnvironment::opaque_effect("hi");
    }

    // match, Option, tuples with labels.
    fn matched(c: AChoice) -> o: Option<integer> {
        match c {
            AChoice::Nothing => None,
            AChoice::One(a) => Some(a),
            AChoice::Two(a, b) => { let t = (first: a, second: b); Some(t.first + t.second) }
        }
    } where {
        fact (AChoice::Two(2, 3)) -> Some(5);
        fact (AChoice::Nothing) -> None;
    }

    fn both(a: integer, b: integer) -> c: AChoice { AChoice::Two(a, b) }

    // Records, sequences, loops: fold over a sequence, until.
    fn loops(ps: [APoint]) -> s: integer {
        let sum = ps.fold(total: 0) { p -> total + p.x * p.y };
        until((k: sum, steps: 0), k <= 1) { (k / 2, steps + 1) }.steps
    } where {
        fact ([APoint { x: 2, y: 4 }]) -> 3;
        fact ([]) -> 0;
    }

    // A loop invariant, and a tree read by induction.
    fn counted(xs: [integer]) -> c: integer { xs.fold(c: 0) { x -> c + 1 } } where {
        claim all_counted: c == n by invariant n;
    }
    fn size(t: ATree) -> n: integer {
        match t { ATree::Leaf => 0, ATree::Node(l, _, r) => size(l) + 1 + size(r) }
    } where {
        claim never_negative: 0 <= n by induction t;
        fact (ATree::Node(ATree::Leaf, 5, ATree::Leaf)) -> 1;
    }

    // Ranges, type parameters, functions as values.
    fn digit(n: 0..=49) -> d: 0..=9 { n % 10 } where {
        claim at_most: d <= n;
        fact (42) -> 2;
    }
    fn generic<T>(xs: [T], fallback: T) -> o: T {
        if xs.len() == 0 { fallback } else { xs[0] }
    } where {
        fact ([7, 8], 0) -> 7;
        fact ([], true) -> true;
    }
    fn fee(n: integer) -> c: integer { if n > 1 { n } else { 1 } }
    impl AlwaysPositive for fee;
    fn takes_a_function<F: AlwaysPositive>(f: F, n: integer) -> c: integer { f(n) + 1 } where {
        claim paid: c >= 2;
        fact (NamedPartOfTheSystem::fee, 3) -> 4;
    }

    // A rule over many points, and a proof by its step.
    fn half(n: 0..=9) -> h: 0..=9 { n / 2 } where {
        claim floor: h * 2 <= n && n < h * 2 + 2;
        rule everywhere: half::floor |- all x in (n: 0..10): correct(half, x);
        rule up: correct(half, (4)) |- correct(half, (5));
        rule five: half::up, correct(half, (4)) |- correct(half, (5)) by ponens;
    }

    // A partial record is written only in part: `..` keeps the rest.
    fn reset(r: APartialRecord) -> q: APartialRecord { APartialRecord { stated: 0, ..r } } where {
        claim zero: q.stated == 0;
        fact (APartialRecord { stated: 5, .. }) -> APartialRecord { stated: 0, .. };
    }

    // Values known only by their name in a row: `#a`.
    fn same_thing(a: AnOpaqueThing, b: AnOpaqueThing) -> s: bool { a == b } where {
        fact (#a, #a) -> true;
        fact (#a, #b) -> false;
    }
    fn same_record(a: AnOpaqueRecord, b: AnOpaqueRecord) -> s: bool { a == b } where {
        fact (#a, #a) -> true;
        fact (#a, #b) -> false;
    }

    // Machine integers, and a type parameter written at the call.
    fn narrowed(n: integer) -> r: Result<u8, OutOfRange> { u8::try_from(n) } where {
        fact (300) -> Result::Err(OutOfRange { value: 300, lowest: 0, highest: 255 });
    }
    fn empty<T>() -> xs: [T] { [] }
    fn turbofish(n: integer) -> m: integer { generic(empty::<integer>(), n) } where {
        fact (2) -> 2;
    }

    // Text, `!`, a fold carrying several values.
    fn text(t: [~char]) -> b: bool { !t.starts_with("no") } where {
        fact ("yes") -> true;
        fact ("no way") -> false;
    }
    fn mean(xs: [integer]) -> m: integer {
        let c = xs.fold((sum: 0, n: 0)) { x -> (sum + x, n + 1) };
        if c.n == 0 { 0 } else { c.sum / c.n }
    } where {
        fact ([2, 4]) -> 3;
        fact ([]) -> 0;
    }

    // Steps from a start: claims of every state the steps reach.
    fn start() -> s: integer { 0 }
    fn step(s: integer, up: bool) -> t: integer {
        if up && s < 2 { s + 1 } else { s }
    } where {
        steps from start;
        claim capped: t <= 2;
    }

    // Rationals are exact; `within` compares with a tolerance.
    fn close(a: rational) -> b: bool { within(a * 3.0, 1.0, 0.1) } where {
        fact (1/3) -> true;
        fact (0.5) -> false;
    }

    // A claim of the part, for every value.
    claim same: all n: integer { full_body(n, n) == 0 };

    // What it promises, and what the promise rests on.
    ensure promise: "the distance between two numbers is never negative"
        from (full_body::distance, same, hypothesis);
}

// A part made of parts: an outer part holds only parts, requires,
// ensures and end-to-end rows. A part that fulfils a contract says so.
subject NamedOuterPart {
    ensure measured: "every inner part measures more than it is given"
        from (InnerPart::above);

    subject InnerPart {
        record { scale: integer } where {
            claim positive: self.scale >= 1;
        }
        // The contract applied: one block per contract, holding the
        // methods that fulfil it. `AWeight` extends `AMeasure`, so it
        // takes `Unit` from there. Check reads `lighter` of them.
        impl AMeasure {
            type Unit = integer;
            fn measure(self, u: integer) -> n: integer { u + self.scale } where {
                claim above: n >= u + 1;
            }
        }
        impl AWeight {
            fn weight(self, u: integer) -> w: integer { u + self.scale - 1 }
        }
        ensure above: "it measures one more than it is given, at least"
            from (measure::above);
    }
}

// A part reopened, here or in another file, to add to it.
subject NamedOuterPart::InnerPart {
    fn bigger(self) -> b: InnerPart { InnerPart { scale: self.scale + 1 } } where {
        fact (InnerPart { scale: 1 }) -> InnerPart { scale: 2 };
    }
}

// A contract used as a bound: `M: AMeasure` takes any part that says
// `impl AMeasure`, and the body calls only the contract's methods.
subject NamedContractUser {
    fn total<M: AMeasure>(m: M, us: [M::Unit]) -> n: integer {
        us.fold(n: 0) { u -> n + m.measure(u) }
    }
    fn heavier<W: AWeight>(w: W, u: W::Unit) -> d: integer {
        w.measure(u) - w.weight(u)
    } where {
        // Holds by the contract's claim `lighter`, whatever the part.
        claim not_lighter: d >= 0;
    }
    // Called on the part that fulfils the contract.
    fn on_inner(us: [integer]) -> n: integer {
        total(NamedOuterPart::InnerPart { scale: 2 }, us)
    } where {
        fact ([1, 3]) -> 8;
        fact ([]) -> 0;
    }
}

```

`mitra check` finds it coherent: 93 of its 95 comparisons hold, and the
two claims about the calls a run makes (`once`, `same_text`) are left
unknown, for `mitra mc` to read on every path. The
[language reference](docs/reference/README.md) explains each form.

### A real one

A division that gives 0 when dividing by 0. The model
([examples/div/model.mitra](examples/div/model.mitra)):

```mitra
subject calc {
    require inputs: "a and b are whole numbers from 0 to 9";

    fn div(a: integer, b: integer) -> q: integer where {
        claim spec: if b == 0 { q == 0 } else { q * b <= a && a < (q + 1) * b };
        claim bounded: b == 0 || q <= a;
        fact (6, 2) -> 3;
        fact (7, 2) -> 3;
        fact (9, 3) -> 3;
        fact (5, 0) -> 0;
        rule everywhere: div::spec |- all x in (a: 0..10, b: 0..10): correct(div, x);
    }

    ensure divides: "div gives a / b rounded down, and 0 when b is 0"
        from (div::spec, inputs);
}
```

The code says which function it implements, and each test says what it
measures ([examples/div/src/lib.rs](examples/div/src/lib.rs)):

```rust
// mitra: implements calc::div
pub fn div(a: u32, b: u32) -> u32 {
    if b == 0 { 0 } else { a / b }
}

// mitra: measures calc::div (6, 2) -> 3
#[test]
fn div_by_two() { assert_eq!(div(6, 2), 3); }
```

`mitra check` finds the model coherent: its facts keep its claims.

```text
check: well formed; agree: 9 comparisons, 9 hold, 0 findings
```

Now suppose the code is wrong, `a / b + 1`, and two tests fail.
`mitra explain` says the model no longer explains the system, and
`mitra blame` puts the tie between the model and `src/lib.rs` first:

```text
contradicted calc::div at src/lib.rs/div 0.32 (b 0.00, d 0.36, u 0.64: 0 for, 3 against, …)
diagnosis 1 (doubt 0.25): drop calc::div at src/lib.rs/div (only the model says it); …
```

Read it as: "the code at `src/lib.rs/div` is probably not the `div` of
the model". [Getting started](docs/getting-started.md) walks through
this example step by step.

## Where to go next

- [Getting started](docs/getting-started.md): build Mitra, run it on
  the example, break it, then take a project of yours, with the tests it
  has, from a first model to a bug found.
- [Language reference](docs/reference/README.md): from the big ideas
  down to every form, then every error code.
- [Design notes](docs/design/): why each choice was made.

## Status

Mitra is early. What works today:

- the language of [the reference](docs/reference/README.md): parts,
  functions, claims, facts, evals, rules and proofs, records, enums,
  sequences, text, loops, trees, machine integers, claims about calls,
  type parameters, functions as values, partial bodies, contracts, and parts known by name across the project's folders;
- ties to Rust code, and evidence from `cargo test`, your ordinary
  `assert_eq!` tests included (one `use mitra::assert_eq;` in their
  module), and from a file of reviews and measurements written by hand;
- the three commands, and three more to look inside a model: `mc`
  (every path a run can take), `search` (the promises a claim needs)
  and `trace` (the calls of a run); and `ties`, how densely the code
  and the model are tied. `check` and `explain` also write what they say
  as JSON (`--json`). Error messages are in the style of `rustc`.

Not yet: other languages than Rust, and colours. Each lands in the
reference when it lands in the code.

A VS Code grammar is in [editors/vscode](editors/vscode).

## Build

```text
cargo build --release
target/release/mitra check examples/div/model.mitra
```

The workspace: `crates/mitra-lang` (the language; reads no file, knows
no code language), `crates/mitra-store` (the disk: the project, its
`mitra.toml`), `crates/mitra-cli` (the `mitra` command), `crates/mitra-git` (its plugin
`mitra git`, which compares two git revisions). What is
Rust's is under `rust/`: `rust/mitra-rust-reader` (reads Rust code and
`cargo test`), and `rust/mitra-rust-test` with `rust/mitra-rust-derive`
(the test macros, a dev-dependency of yours: `mitra = { package =
"mitra-rust-test", … }` keeps them `mitra::assert_eq!`).

MIT licence.
