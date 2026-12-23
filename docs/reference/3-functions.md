# 3. Functions and claims

## Opaque, or with a body

A function says what a part does. It takes named inputs and gives a
**named result**:

```mitra
    fn light() -> w: rational;
```

With no body, it is **opaque**: the model does not say how it works,
only what is claimed of it. The world often works this way: how the
sun shines, how an LLM answers.

A function of a subject needs one or the other: a body, or a `where`
body that says something of it. With neither, the model says nothing of
it, and that is an error, [M044](codes/M044.md). Only a function of an
environment may stand bare, since the world answers it.

With a body, Mitra can run it:

```mitra
    fn speed(h: rational) -> v2: rational { 2.0 * 9.81 * h } where {
```

A body is a block, as in Rust: `let`s, then the value it gives, with no
`return` ([chapter 4](4-values.md#blocks-let-and-if)).

## Claims

After the signature or the body, `where { … }` holds what is said of
the function. A **claim** is a named `bool` expression over the inputs
and the result. From [examples/div/model.mitra](../../examples/div/model.mitra):

```mitra
    fn div(a: integer, b: integer) -> q: integer where {
        claim spec: if b == 0 { q == 0 } else { q * b <= a && a < (q + 1) * b };
        claim bounded: b == 0 || q <= a;
```

A claim says what must be true for every input. `div` has no body:
its claims are its spec.

## Facts

A **fact** is one row of the function, in the `where` beside claims and
rules: the inputs, always in parentheses, then the result.

```mitra
        fact (6, 2) -> 3;
        fact (7, 2) -> 3;
        fact (9, 3) -> 3;
        fact (5, 0) -> 0;
```

One input is still written in parentheses: `(5.0) -> 98.1`. A fact may
have a label: `fact small: (2) -> 4;`.

```mitra
    fn twice(x: integer) -> y: integer { x + x } where {
        fact small: (2) -> 4;
        fact (3) -> 6;
    }
```

Facts are unit rows: one function, one call. Scenarios over several
calls, and what the whole system does end to end, go in an `evals`
block ([Parts](2-parts.md#evals-scenarios-in-given-when-then)); its
tests are read as functions with facts, and a message names their rows
by where they were written: `fact 2`, `the scenario of test \`t\``,
`line 3 of test \`t\``.

### Facts in a world

A function that calls the environment gives a result that depends on
what the world gave it: the same input can give two results on two
days. Its facts say the world too, in the form of behaviour-driven
testing (BDD): `given` what the world gave, `when` the inputs, `then`
the result. From
[examples/language/worlds.mitra](../../examples/language/worlds.mitra):

```mitra
        fact given Sun::light() -> 2.0 when (5.0) then 10.0;
        fact given Sun::light() -> 3.0 when (5.0) then 15.0;
```

`(6, 2) -> 3` is short for `when (6, 2) then 3`. After `given` comes a
function with no body (by its path, or its name when only one function
has it), what it was called with, and what it gave. A call is given at
most once a row, for each list of arguments (M022).

`_` is any argument, as in a Rust pattern. A row with written arguments
wins where it fits, whatever the order:

```mitra
        fact given Sun::hour(_) -> 6 when (1, 3) then 0;
        fact given Sun::hour(_) -> 6, Sun::hour(2) -> 7 when (1, 2) then 1;
```

Two givens with `_` that both fit one call and give two values leave it
with no value: which is meant is not said (A026).

`_` is also any value elsewhere in a row: an input, a field, what a
call gave. The row then holds for every value there, as a
claim: `when (_, P { a: 2, b: _ }) then 2` says the result is 2 whatever
the text and `b`. A run that reads a `_` has no one value there, and
says so (`_` is not known). `mitra mc` writes the rows it finds this
way, `_` where the path never read the value.

### What a run does to the world

A body calls the environment for what the call does in a block, `e;
r`. `then` lists such calls after the value, or alone. From
[examples/language/calls.mitra](../../examples/language/calls.mitra):

```mitra
        fact when ("hi") then 2, Disk::write("notes.txt", "hi");
        fact when ("hello") then Disk::write(_, "hello");
        fact ("") -> 0;
```

Each listed call is to a function with no body (M022 otherwise), and the
run makes it at least once, with those arguments, `_` any: one it does
not make is a finding (A011), which lists the calls it made. Calls not
listed are not compared. A call is told from a value by its name,
lowercase as a function's, where a variant's is `CamelCase`. An evals
test says the same with `then once Disk::write(_, "hello");`.

### A fact is one run

A fact is one run of the model, in the world it states: everything it
states is used, and on a function with a body it holds or fails, never
unknown. It fails when:

- the body gives another value (A002);
- the run calls a function with no body that has no value there: not
  given in the row, and none of that function's own facts is at those
  arguments (A014). A function with a body never needs a `given`;
- the claims of such a function keep the run from giving the value the
  row says (A017);
- a `given` the run never calls (A015), or one a claim of its function
  refuses (A018);
- the run reaches the step or depth budget (A016), or an `until` comes
  back to its values (A013).

```text
finding[A014]: fact 0: fails: no value for `Disk::big(3)`: the run calls it, and nothing gives it there; give it in the row (`given Disk::big(3) -> …`), or give `Disk::big` a body
finding[A015]: fact 0: `Disk::small(3)` is given but never called: the run calls `Disk::big(3)`
```

A row of an evals test is one run too, and fails the same ways, but it
only checks the model. When its run calls a function with no body that
no `given` answers, the claims of that function decide: the row holds
when they force what it expects, and fails when they refuse it (A017).
When they allow both, the row is **left to the system**, a hint
([A031](codes/A031.md)), and the test tied to it decides. A `stub`
answers only what the givens say, so there a missing one is A014.

An input known only in part, a record with `..`, is not one run: such a
fact is read as a claim, and may be unknown (A007). A fact of a
function with no body is not run by `check`: a test that measures the
code at its input decides it.

## Claims about the calls a run makes

A claim can say what a run of the function calls, and in what order:
"it writes at most once", "it writes only after it looked". From
[examples/language/routes.mitra](../../examples/language/routes.mitra):

```mitra
        claim once_at_most: at most 1 Disk::write(_, _);
        claim looked_first: Disk::write(_, _) only after Disk::exists(_);
        claim kept: never Disk::write(_, _) || n == 1;
```

| Form | Holds when the run |
|---|---|
| `never f(…)` | makes no such call |
| `once f(…)` | makes exactly one |
| `exactly n f(…)`, `at least n f(…)`, `at most n f(…)` | makes that many |
| `f(…) only after g(…)` | makes each `f` call after some `g` call; `g(…) -> v` asks that `g` gave `v` |
| `always f(x): c` | makes only calls where `c` holds of `x` |

Each input, and what the call gave, is a pattern ([chapter
4](4-values.md#enums-and-match)): `_` for any, `Ok(id)`,
`Err(Failure::Late(_))`; or a value to compare with. A name in a pattern
(`Tool::call(t, _)`) must be read again, in the other pattern or the
condition (P018). The function named must be one of the model (M036),
and a route claim sits on a function with a body (M035).

For anything else, `calls(f)` gives the run's calls to `f` as a
sequence of records, `(at, ended, takes, gives)`: their order, their
inputs by name, their result.

```mitra
        claim same_text: calls(Disk::write).all { c -> c.takes.text == text };
```

`check` rarely decides a route claim: it needs a value for every call
to the environment, so most are unknown (A007). `mitra mc` runs the
function with the environment's answers left open, one path for each
way they can go, and says which claims hold ([chapter 8](8-commands.md#mc)).

## Steps from a start

Some promises are about a system called again and again: "a yes works
once", "a message is kept once, even when it is sent twice". A **step
function** says one step, `step(state, event) -> state`, and
`steps from start;` in its `where` names the function that gives the
first state:

```mitra
subject Counter {
    fn start() -> s: integer { 0 }
    fn step(s: integer, up: bool) -> t: integer {
        if up && s < 2 { s + 1 } else { s }
    } where {
        steps from start;
        claim capped: t <= 2;
    }
}
```

Its claims hold of every state the steps reach from the start, not of
any one call: `capped` is false of `step(5, false)`, and true of each
state from 0. `check` (and `mc`) run the step function over every
sequence of `[symbolic] depth` free events, 3 by default, and read its
claims after each step. A claim false at some step is
[A024](codes/A024.md), with the events as a row.

A step takes two inputs and gives the type of the first; it has a body;
its start takes nothing and gives the state; `steps from` is written
once. Otherwise [M039](codes/M039.md). The events can be an enum of what
the world may do (a message lost, sent again, a restart): that enum and
the step are model code, in a part with a comment saying how the world
behaves.

## Type parameters

A function may take **type parameters**, as in Rust: each stands for a
type given at each call. From
[examples/language/generics.mitra](../../examples/language/generics.mitra):

```mitra
    fn first<T>(xs: [T], d: T) -> o: T {
        if xs.len() == 0 { d } else { xs[0] }
    } where {
        fact ([7, 8], 0) -> 7;
        fact ([], true) -> true;
    }
```

At a call, Mitra reads each parameter from what the call is given, then
from where its result goes (a result, a field, an argument, the other
side of `==`), as it reads a bare `None`. When nothing tells it, write
it after `::`, Rust's turbofish; with neither, it is P009, and Mitra
never guesses:

```mitra
    fn empty<T>() -> xs: [T] { [] }
```

```mitra
    fn start(n: integer) -> m: integer {
        first(empty::<integer>(), n) + double(n)
    } where {
        fact (2) -> 6;
    }
```

The `::` keeps `empty<integer>()` from reading as two comparisons. A
call that gives more or fewer types than the function has is P019.

`T: Number` says `T` is a number type, so `+` and `<` work on it; a
call giving it another type is P020. With no bound, a `T` can be
passed on and compared with `==`, which every type has: unlike Rust,
there is no `PartialEq` to write.

```mitra
    fn double<T: Number>(x: T) -> y: T { x + x }
```

**How it is checked.** Such a function is checked once, whoever calls
it: at a **stand-in** type for each parameter, of three values that
hold nothing, written `a₁`, `a₂`, `a₃` for `A`. With no bound, the body
cannot look inside a `T`, only pass it on and compare it, so what holds
at the stand-in holds at every type (parametricity: QuickCheck tests
Haskell's `reverse` at one type for the same reason). `T: Number`
stands for `integer`, and the claims are read at `rational` too.

```mitra
    fn pick<A>(a: A, b: A, left: bool) -> c: A {
        if left { a } else { b }
    } where {
        claim from_inputs: c == a || c == b;
    }
```

A call or a row at other types runs the same body at those types, as a
function of its own named by them: `first<integer>`, `first<bool>` in
`mitra trace`. A row is read against the claims there too. A row a test
measured at types no call of the model uses makes that function as
well, when `mitra explain` reads it.

## Functions as values

An input may be a function: `f: fn(rational) -> rational` takes any
function from a rational to a rational, as Rust's `fn` pointer type.
The body calls it by its name, or passes it on; a row names the
function by its path. From
[examples/language/functions.mitra](../../examples/language/functions.mitra):

```mitra
    fn twice(f: fn(rational) -> rational, p: rational) -> q: rational { f(f(p)) } where {
        fact (Prices::with_tax, 2.0) -> 2.88;
        fact (Prices::halve, 2.0) -> 0.5;
    }
```

```mitra
    fn four(f: fn(rational) -> rational, p: rational) -> q: rational { twice(f, twice(f, p)) }
```

A contract of one function and no `self` is fulfilled by plain
functions, `impl Positive for fee;`, and bounds a type parameter as a
part's contract does: `F: Positive` takes only a function that says so
(P020).

```mitra
contract Positive {
    fn f(x: integer) -> y: integer;
    claim above(x: integer): Positive::f(x) >= 1;
}
```

```mitra
    fn charged<F: Positive>(f: F, n: integer) -> c: integer { f(n) + 1 } where {
        claim paid: c >= 2;
        fact (Prices::fee, 3) -> 4;
    }
```

A function with type parameters may take a function over them, as
Rust's `fn count<T>(xs: &[T], keep: fn(&T) -> bool)`:

```mitra
    fn count<T>(xs: [T], keep: fn(T) -> bool) -> n: integer {
        xs.fold(n: 0) { x -> if keep(x) { n + 1 } else { n } }
    } where {
        fact ([4.0, 12.0, 30.0], Prices::costly) -> 2;
    }
```

A bound may name an earlier parameter, `fn kept<T, F: Pred<T>>(xs:
[T], f: F)`. Such a function is made at its types first, `count<rational>`,
then at the functions it is given, `count<rational><Prices.costly>`;
checked once, it is at stand-in types with `keep` opaque.

Only named functions are values: no closure, and no name, record,
sequence or result holds a function (P023). Functions are never
compared with `==` (P022): two are the same when they give the same at
every input, which no run shows. Only an input that is a function is
called by its name (P024).

**How it is checked.** Such a function is checked once with each
function input opaque, `twice.f.fn`, known by nothing; a bounded one,
`charged.f.Positive`, is known by the claims of its contract on one
call of its function, so `paid` holds by `above`. A claim over two
calls, `f(a) <= f(b)`, is not read there yet. Each call or row at a
named function runs that function, as a function of its own named by
it: `twice<Prices.halve>` in `mitra trace`. A test tied to such a
function is matched by position; the reader does not compare function
types (finding 48).

## Partial bodies

A body may leave a value unstated with `_`: some value of its type,
not said which. The body says the nominal case and leaves the rest to
the world. From
[examples/language/partial.mitra](../../examples/language/partial.mitra):

```mitra
    fn who(recognised: bool) -> p: Person {
        if recognised { Person { role: _ } } else { Person { role: Role::Stranger } }
    } where {
        claim unvouched: recognised || p.role == Role::Stranger;
        fact (true) -> Person { role: Role::Owner };
        fact (false) -> Person { role: Role::Stranger };
    }
```

"How a known voice maps to a role is not said, but an unknown voice is
always a stranger." A `_` goes wherever its type is known: a field, a
variant's value, a whole result, or a condition, `if _`, which is a
`bool`. Where nothing tells its type it is P009, as for `None`.

```mitra
    fn pin(text: [~char]) -> a: Result<[~char], Role> {
        if _ { Result::Ok(text) } else { Result::Err(_) }
    } where {
        claim kept: match a { Ok(t) => t == text, Err(_r) => true };
    }
```

Rust's `todo!()` stops a run; Lean's `sorry` is accepted and marked
unproven. Mitra's `_` is Dafny's `if *` and `x := *`: any value, and
what is read must hold for each.

**How it is checked.** Each `_` is a value of the function's inputs, as
an opaque function of them, `who._1` in findings and in `mitra trace`:
the same inputs give the same value. A claim holds when it holds
whatever the `_` give; one that rests on them stays unknown, and says
which `_` and what value breaks it. A row of the function holds when
some values of the `_` give it, and fails (A002) when none does.

A caller's row gives a partial body with `given`, as it gives a function
with no body, and the run takes that value. What it gives must be what
some values of the `_` give at those arguments: when none does, it is
A027, and it counts against the model.

```mitra
    fn opens(recognised: bool) -> o: bool { who(recognised).role == Role::Owner } where {
        claim stranger_shut: recognised || !o;
        fact given Identity::who(true) -> Person { role: Role::Owner } when (true) then true;
    }
```

A test tied to a partial body is read on its results, as for any body: the
code need not be written as the model is.

## For every value: `all`

A claim holds for every input of its function. `all x: T { p }` names
more values: `p` for every value of `T`, as Lean's `∀ x : T, p`, Dafny's
`forall x: T :: p` or SPARK's `(for all X in T => P)`. From
[examples/language/quantifier.mitra](../../examples/language/quantifier.mitra):

```mitra
    fn add(xs: [[~char]], y: [~char]) -> ys: [[~char]] { xs ++ [y] } where {
        claim kept: all n: [~char] { !has(xs, n) || has(ys, n) };
        fact (["a"], "b") -> ["a", "b"];
    }
```

`all a: bool, b: integer { … }` names several. It is written only in a
claim (P025): a body is run, and no run goes through every text. For
values of a sequence the body has, `xs.all { x -> … }` is the form.

**How it is checked.** At each point a claim is read, the values tried
for `n` are drawn from that point: the values of its type the inputs
hold, at any depth, then the values worth trying of the type, and a
text none of them is. One that breaks the claim is a finding, said with
it: `claim off: false where n = 1`. Over a finite type (`bool`, an enum
whose variants hold nothing) every value is read. A claim also holds
where bounds show it whatever `n` is, or where linear facts show it for
`n` free. Otherwise it is unknown, and says that `all` over its type is
not read through every value: an evals test carries what rests on it.

A row a test measures (`mitra explain`) reads an `all` at the values of
its type the row holds, and a text none of them is: one that breaks the
claim counts against it; none breaking it, the row agrees with the claim
there, not for every value.

## What `mitra check` does with them

`check` compares everything the model says twice:

| It compares | With | Finding when they disagree |
|---|---|---|
| a body | each claim | A001 |
| a body | each example | A002 |
| an example | each claim | A003 |
| the claims | each other: can any result keep them all? | A004 |

A comparison **holds** when Mitra shows it for every input: by bounds,
or by trying every point when there are few enough (64 by default,
`--points N`). The points tried are the examples first, then each
example made one step smaller (a sequence with one value fewer, a tree
in place of the tree that holds it), which keeps the names an example
joins, then small values of each input. Otherwise a claim is **unknown** (A007): Mitra tried, found
nothing wrong, and could not cover every input. That is not an error.
It says where evidence is needed.

An `if` on a comparison is read on each side apart: `if c < 1 { 1 }
else { c }` where `c < 1`, then where `1 <= c`, so a claim `w >= 1` of
it holds. On two inputs, `if c <= d { d - c } else { c - d }`, each side
is read as linear facts, and `w >= 0` holds too.

From [examples/language/parts.mitra](../../examples/language/parts.mitra),
a claim over every integer target:

```text
finding[A007]: claim `keeps_target`: unknown, not decided by bounds over all of what it reads, nor at 26 points
 --> Heater::decide
```

`check` also points out three gaps that no comparison shows. They are
findings, and refuse nothing:

- a case of an enum that the bodies never make, while they make the
  others (A019);
- a failure that a body turns into an ordinary value, with no example
  or claim about it (A020);
- an input a body never reads (A021). Start its name with `_` to say
  that is meant, as in Rust.

## Ranges

An integer input or result can be given a range: `0..=9` is an
`integer` from 0 to 9, checked. From
[examples/language/values.mitra](../../examples/language/values.mitra):

```mitra
    fn digit(n: 0..=49) -> d: 0..=9 { n % 10 } where {
        claim at_most: d <= n;
        fact (42) -> 2;
    }
```

With 50 inputs, `check` tries them all, and the claim holds. A result
outside its range is a finding (A001 "its range"); an example outside it
is M026.
