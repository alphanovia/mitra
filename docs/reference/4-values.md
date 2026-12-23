# 4. Values

Mitra's expressions follow Rust's, with a few differences flagged below.
Every example here is from
[examples/language/values.mitra](../../examples/language/values.mitra).

## Built-in types

| Type | Values | Note |
|---|---|---|
| `bool` | `true`, `false` | |
| `integer` | `3`, `-3` | any size, exact |
| `rational` | `9.81`, `1/3` | an exact fraction, never rounded |
| `char` | `'a'`, `'\n'` | one grapheme, what a reader sees as one letter |
| `byte` | | one byte of text |
| `[~char]` | `"abc"` | text |
| `0..=9` | | an `integer` checked to be in a range |

No conversion is ever implicit: `2` is an `integer`, `2.0` a `rational`,
and `2 + 2.0` is an error.

## Machine integers

`i8` to `i64` and `u8` to `u64` are Rust's machine integers: `+ - * / %`
and comparisons on two of one type. A whole number beside one is of its
type, and so is a sum or product of whole numbers alone: in `a < 1 + 1`,
`1 + 1` is a `u8` when `a` is. A literal past it (`300` as a `u8`) is
refused.

| Write | Gives |
|---|---|
| `x as i64` | `x`, of any integer type, as an `i64` (or `integer`, `i8` to `u64`); no value past its range |
| `integer::from(x)` | `x` as an `integer` |
| `i64::from(x)` | `x` as a type that holds every value of it |
| `u8::narrow(n)` | the `integer` `n` as a `u8`; no value past its range, as `1 / 0` |
| `u8::try_from(n)` | `Ok` of it when it fits, else `Err(OutOfRange { value: n, lowest: 0, highest: 255 })` (std, known with no `use`) |

Mitra's `as` is checked, as Dafny's: it never wraps, unlike Rust's.
`x as T` says that `x` fits in `T`. A widening (`u8` as `i64`, any
machine type as `integer`) always does; a narrowing past the range has
no value, as `u8::narrow`, whatever `[model] overflow` says; when bounds
do not show a narrowing fits, check says so (A029) and explain asks for
a bound or a test past it (X022); neither refuses. Bounds read the
inputs' types, the `if` tests around the cast, and the claims of an
input's record: with `claim small: self.items.len() <= 10000` on the
record, `self.items.len() as i16` is shown to fit. A
`rational` is no integer type: `as` never rounds it. `generate` writes
`T::try_from(x).expect(…)`, never Rust's `as`. It binds tighter than
`*`: `a * b as i64` is `a * (b as i64)`.

```mitra
    fn twice(b: u8) -> c: i64 { b as i64 * 2 } where {
        fact (255) -> 510;
    }
```

A result past the range does what `[model] overflow` in `mitra.toml`
says: no value (`"fail"`, Rust's debug build), taken around (`"wrap"`,
Rust's release build), or the nearest end (`"clamp"`). A body with no
value at some inputs that no claim nor fact reads is said by check
(A030), with the inputs and why. `/` on whole
numbers rounds toward zero, as in Rust, or down (`[model] division =
"floor"`, as in Python), and `%` follows: `-7 / 2` is `-3` and `-7 % 2`
is `-1`; floored, `-4` and `1`. Machine floats (`f64`) come later.

## Tuples and records

`(a, b)` is a tuple, read with `t.0`, `t.1`. Its places may have
labels: `(sum: 3, n: 2)`, of type `(sum: integer, n: integer)`, read
with `t.sum` or `t.0`. There is no tuple of one value: `(x)` is just
`x`.

A record has named fields:

```mitra
subject record Point { x: rational, y: rational }
```

Built with `Point { x: 3.0, y: 4.0 }`, read with `p.x`, changed into a
new value with `Point { x: 0.0, ..p }`.

A record may hold its values in order instead, as Rust's tuple struct
and as an enum's variant do:

```mitra
subject record Id(integer)
```

Built with `Id(5)`, read with `id.0`, `id.1`, written back `Id(5)`. A
part's own record is written the same way, `record(integer, bool)`.
Each record is written in its own form: `Id { … }`, or `Point(…)` for
one that names its fields, is P003, which says the form to write.

A record that ends with `..` has fields the model does not state: the
code holds more than the model says (a cache, a file handle).

```mitra
subject Thermostat {
    record { target: integer, on: bool, .. }

    fn heats(self) -> b: bool { self.on } where {
        fact (Thermostat { target: 20, on: true, .. }) -> true;
    }
}
```

- No whole value of it is written: only one known in part, `Thermostat
  { target: 20, on: true, .. }`, in a row or the store. A
  function that makes one has no body, or makes it from another,
  `Thermostat { on: false, ..t }`, which keeps the rest.
- Its stated fields are read as usual. `a == b` of two is not known:
  the fields not stated may differ.
- A row or a measurement is compared on the fields it states.
- `..` comes last. It is Rust's struct pattern, `Point { x, .. }`, used
  in a type.

## Named values: `#a`

In a row (a fact, or a test's `given` and `let`), `#a` is **one value
known only by its name**.
The same name in one row is the same value; two names are two different
values. Nothing else of it is known. TLA+ calls these model values,
Alloy atoms; Rust has nothing like it (a test builds two real values).

```mitra
subject record Tree { .. }

environment Coder {
    fn code() -> t: Tree;
    fn fix(t: Tree) -> u: Tree;
    fn score(t: Tree) -> n: integer;
}

subject Factory {
    fn run() -> n: integer { Coder::score(Coder::fix(Coder::code())) } where {
        fact given Coder::code() -> #before,
                  Coder::fix(#before) -> #after,
                  Coder::score(#after) -> 3
            when () then 3;
    }
    fn same(a: Tree, b: Tree) -> s: bool { a == b } where {
        fact (#a, #a) -> true;
        fact (#a, #b) -> false;
    }
}
```

- Its type is the one of the place it goes to, as `None`'s is.
  `Tree::#a` writes it, where the place does not tell.
- `#a == #a` is true, `#a == #b` false; `#a == Tree { .. }` is not known.
  A field of `#a` is not known.
- A given is read at its arguments, as any: `Coder::score(#after)`
  answers a call on `#after`, not one on `#before` (A014 then).
- A name holds in one row; the same name in two rows is
  two unrelated values.
- Only of a type whose values are not all written: a record with `..`,
  an opaque record (`record Model;`), a type parameter (`([#a, #b]) ->
  Some(#a)` of `fn first<T>`). Of any other, and one name of two types
  in a row, M038.
- Not in a body or a claim, which read the values given (P003); not in
  the store, where a test builds real values.

## Blocks, `let` and `if`

```mitra
    fn far(p: Point) -> d: rational {
        let dx = p.x;
        let dy = p.y;
        dx * dx + dy * dy
    } where {
```

A block is Rust's: `{ let x = e; … last }`. Each `let x = e;` names a
value for the rest of the block, and the block gives its last
expression. A body is a block, and so is each branch of an `if`; any
other place writes one in braces: `claim c: { let d = v - w; d * d < 1.0 };`.

`e;` drops what `e` gives, which must be `()`: it is written for what it
does, a call to the environment. Dropping another value is an error
(P016), where Rust only warns for some types: name it with `let` to use
it. A block that ends with `;` gives `()`. `let x = e in b` is no longer
read; the error says how to write it.

`if c { a } else { b }` is Rust's, and always has an `else`.

## Enums and `match`

An enum is one of its variants, each holding values in order:

```mitra
subject enum Shape { Dot(Point), Square(rational) }
```

```mitra
    fn area(s: Shape) -> a: rational {
        match s { Shape::Dot(p) => 0.0, Shape::Square(side) => side * side }
    } where {
        fact (Shape::Square(3.0)) -> 9.0;
    }
```

A variant is written after its enum, `Shape::Dot(p)`, in a value and in
a pattern, as in Rust. Only the four of Rust's prelude stand alone:
`Some`, `None`, `Ok` and `Err`, always `Option`'s and `Result`'s. Any
other alone, `Dot(p)`, is P007, and so are those of the other enums of
the standard model: `Exit::Success`, `IoError::NotFound`.

A variant may name what it holds instead, as Rust's does:

```mitra
subject enum Step { Move { x: integer, y: integer }, Stop }
```

```mitra
    fn far(s: Step) -> d: integer {
        match s { Step::Move { x, y: b } => x + b, Step::Stop => 0 }
    } where {
        fact (Step::Move { y: 2, x: 1 }) -> 3;
        fact (Step::Stop) -> 0;
    }
```

- It is made with every field named, in any order: `Step::Move { x:
  1, y: 2 }`. Not `Step::Move(1, 2)`: P007 says which form it takes.
- An arm binds each field to its own name, `Step::Move { x, y }`, or to
  another, `Step::Move { y: b, .. }`; `..` skips the fields not read, and
  without it every field is bound (P007).
- It is written back the same way, in a row, a finding or the store:
  `Step::Move { x: 1, y: 2 }`. A run holds the values in order all the same.

A `match` tries its arms in order and takes the first whose pattern
fits, as Rust. A pattern is:

| Pattern | Fits |
|---|---|
| `_` | any value |
| `x`, a name in lowercase | any value, bound to `x` |
| `None`, `Some(p)`, `Shape::Dot(p)`, `Step::Move { x: p, .. }` | that variant, when each `p` fits what it holds |
| `(p, q)` | a tuple whose places fit |
| `Point { x: p, .. }`, `Id(p)` | a record whose fields fit |

Each `p` is a pattern too, at any depth: `Err(Failure::Refused(code))`.
Every case needs an arm: P006 shows each one that has none, as a
pattern, `(Shape::Dot(_), Shape::Dot(_))`. An arm the ones above it
already cover is refused (P006), and a pattern binds a name once (P007).
Unlike Rust, there are no guards, no literals and no `|` in a pattern.

```mitra
    fn bigger(a: Shape, b: Shape) -> s: bool {
        match (a, b) {
            (Shape::Square(x), Shape::Square(y)) => x > y,
            (Shape::Square(_), Shape::Dot(_)) => true,
            _ => false,
        }
    } where {
        fact (Shape::Square(3.0), Shape::Square(2.0)) -> true;
        fact (Shape::Dot(Point { x: 0.0, y: 0.0 }), Shape::Square(1.0)) -> false;
    }
```

```mitra
    fn height(s: Option<Shape>) -> h: rational {
        match s { Some(Shape::Dot(Point { y, .. })) => y, Some(Shape::Square(side)) => side, None => 0.0 }
    } where {
        fact (Some(Shape::Dot(Point { x: 1.0, y: 2.0 }))) -> 2.0;
        fact (None) -> 0.0;
    }
```
 `Option<T>` and `Result<T, E>` come
from the standard model ([chapter 7](7-contracts-and-use.md)).

## Trees

An enum may hold itself, as long as one variant does not: that one
ends a value. Unlike Rust, no `Box` is needed, for a model has no
memory layout (as in Haskell, OCaml or Lean).

```mitra
subject enum Tree { Leaf, Node(Tree, integer, Tree) }
```

A function may call itself on a part a `match` takes apart from one of
its inputs, the same input for every call: each call is on a smaller
tree, so it ends (M019 for any other call to itself). A claim on such a
function can be shown `by induction` on that input:

```mitra
    fn size(t: Tree) -> n: integer {
        match t { Tree::Leaf => 0, Tree::Node(l, _, r) => size(l) + 1 + size(r) }
    } where {
        claim counted: 0 <= n by induction t;
        fact (Tree::Leaf) -> 0;
        fact (Tree::Node(Tree::Leaf, 5, Tree::Node(Tree::Leaf, 6, Tree::Leaf))) -> 2;
    }
```

`mitra check` then reads `size(l)` and `size(r)` as numbers the claim
already holds of (each `0 <= …`), and decides the claim for every
variant at once by bounds: `Leaf` gives 0, `Node` gives a sum of
numbers at 0 or more, plus 1. A claim it cannot decide this way is
unknown (A007), never held. It also tries small trees as points, up to
`[agree] height` levels (3 by default; [chapter 8](8-commands.md#mitratoml)).

A tree may also hold a list of trees, a **rose tree**. A call on an
element of a list a `match` took apart ends too, each element being a
smaller tree, as Lean and Coq accept it: through `fold`, or `args[i]`,
and through a field of one, `a.body`.
From [examples/language/generics.mitra](../../examples/language/generics.mitra):

```mitra
subject enum Rose<Op> { Name([~char]), Apply(Op, [Rose<Op>]) }
```

```mitra
    fn size<Op>(e: Rose<Op>) -> n: integer {
        match e {
            Rose::Name(_x) => 1,
            Rose::Apply(_o, args) => args.fold(n: 1) { a -> n + size(a) }
        }
    } where {
        fact (Rose::Apply(0, [Rose::Name("x"), Rose::Apply(1, [])])) -> 3;
    }
```

## Sequences

`[integer]` is a sequence of integers, written `[7, 8]`. `xs.len()` is
its length and `xs[i]` its value at place `i`, from 0. Reading past
the end has no value, as Rust would panic.

```mitra
    fn first_or(xs: [integer], other: integer) -> y: integer {
        if xs.len() == 0 { other } else { xs[0] }
    } where {
        fact ([7, 8], 0) -> 7;
        fact ([], 5) -> 5;
    }
```

A sequence never changes.

## Loops

A loop carries values from one turn to the next, and gives them back
at the end. There are two loops.

`xs.fold(start) { x -> next }` goes over a sequence: for each `x`, the
block gives the next carried values. Carrying one value, it is named
and given back bare:

```mitra
    fn total(xs: [integer]) -> t: integer { xs.fold(sum: 0) { x -> sum + x } } where {
        fact ([1, 2, 3]) -> 6;
        fact ([]) -> 0;
    }
```

What the loop carries is the type of its start; a start that does not
tell all of it, `Some([])`, is told by what a turn gives, as in Rust:

```mitra
    fn kept(xs: [integer]) -> r: Option<[integer]> {
        xs.fold(ts: Some([])) { x ->
            match ts { None => None, Some(before) => if x < 0 { None } else { Some(before ++ [x]) } }
        }
    } where {
```

When neither the start nor a turn tells it, a `let` holding the loop is
told by where its name is used next, as in Rust: below, `ns` is a list
of `Ex<Op>` because `Ex::Ap` holds one there.

```text
    let ns = zs.fold(ns: []) { z -> ns ++ [Ex::Name(z)] };
    Ex::Ap(o, ns)
```

Carrying more, they are a tuple with labels, and the block gives the
next tuple in the same order:

```mitra
    fn mean(xs: [integer]) -> m: integer {
        let c = xs.fold((sum: 0, n: 0)) { x -> (sum + x, n + 1) };
        if c.n == 0 { 0 } else { c.sum / c.n }
    } where {
```

`until(start, done) { next }` is the while loop: it stops at the first
carried values where `done` holds.

```mitra
    fn halvings(n: integer) -> s: integer {
        until((k: n, steps: 0), k <= 1) { (k / 2, steps + 1) }.steps
    } where {
```

Mitra remembers what an `until` has carried. When a turn carries
values it had already carried, every one known, the loop can only go
round again: it stops at once with no value, and `check` says so in an
A013 finding that names the loop, the input and the values that came
back. For example, a loop that forgets to halve, `{ k }` in place of
`{ k / 2 }`:

```text
finding[A013]: fact 0: fails, at n = 4, the `until` in `s::halve`
never ends: what it carries, 4, came back after 1 turn
```

A fact fails so; a claim that reaches the loop is unknown.

A loop whose values never repeat, such as one that counts its turns
while it waits, is stopped by Mitra's step budget (100,000 turns):
a fact fails there (A016), and a claim is unknown (A007). A block
of the wrong type is M005, with a note on what the loop carries.

### Claims kept by a loop

A claim of a function whose body is a loop can be shown `by invariant`:
it holds where the loop starts, and each turn keeps it, so it holds at
the end. From
[examples/language/invariants.mitra](../../examples/language/invariants.mitra):

```mitra
    fn squares(xs: [integer]) -> s: integer {
        xs.fold(s: 0) { x -> s + x * x }
    } where {
        claim positive: 0 <= s by invariant;
```

Many claims are not true at the start: `c == xs.len()` is false while
`c` is 0 and nothing is counted. `by invariant n` names the turns: `n`
is 0 at the start, one more each turn, and the length of the sequence
at the end, so this claim says `c == xs.len()`:

```mitra
    fn count(xs: [integer]) -> c: integer {
        xs.fold(c: 0) { x -> c + 1 }
    } where {
        claim counted: c == n by invariant n;
```

`n` is the claim's own name for the loop's counter, the `i` of a `for` loop. Only a
`fold` has it: an `until` has no count to end at. A claim `by invariant`
of a function whose body is no loop is M033.

A turn is read through the functions the block calls, a few calls deep,
and through what a function with no body it calls promises: with
`g`'s claim `n >= 1`, `xs.fold(m: 0) { x -> m + g(x) }` keeps `m >= k
by invariant k`. The length of a sequence written place by place is its count of
places, whatever each holds: a claim on `r.len()` is decided the same for
`[integer]`, `[bool]`, a sequence of an enum, or of what a call gives. What the start and a turn
do not decide stays unknown (A007), and the finding says which one.

Rust has no invariants; Dafny writes them with `invariant` on the loop.

## Text

Text is `[~char]`: a sequence of letters, kept as bytes, like Rust's
`str`. `s.len()` counts bytes. `a ++ b` joins two texts (`+` is only
for numbers), `a.starts_with(b)` and `a.ends_with(b)` read a prefix and
a suffix, and `a.contains(b)` whether `b` is in `a`, all byte by byte.

A `char` is one grapheme, as Swift's `Character`, not a code point as
Rust's `char`: `'é'` written as e and an accent mark is one char, and
so is `'👨‍👩‍👧'`; `'ab'` is refused (P029). Two chars are equal when
their bytes are (no normalising), and `<` orders them by their bytes.
`s.decoded()` gives a text's letters, its graphemes by Unicode's rules
(UAX #29, the version `[text] unicode` names), as a `[char]`: a loop
goes over it, never over the text itself, whose `len` and `s[i]` are in
bytes. `"\r\n"` is one letter, so it is not `'\n'`.
Texts and chars take Rust's escapes: `\n`, `\r`, `\t`, `\0`, `\\`, `\'`,
`\"` and `\u{e9}`. `generate` writes a char as a Rust `String` holding
its one grapheme, since Rust's `char` holds one code point and `'\r\n'`
is two: `s.decoded()` in generated code gives a `Vec<String>`.

```mitra
    fn is_end(c: char) -> e: bool { c == '\n' } where {
        fact ('\n') -> true;
        fact ('é') -> false;
        fact ('\u{1F600}') -> false;
    }

    fn lines(s: [~char]) -> n: integer {
        s.decoded().fold(n: 0) { c -> if is_end(c) { n + 1 } else { n } }
    } where {
        fact ("a\nb\n") -> 2;
        fact ("é\n") -> 1;
        fact ("a\r\nb") -> 0;
    }
```

```mitra
    fn greet(name: [~char]) -> g: [~char] { "hello " ++ name } where {
        fact ("ana") -> "hello ana";
    }
```

## Operators

`! && || + - * / % == != < <= > >=`, as Rust. `/` on two integers
rounds toward zero, `%` is on integers only, and division by zero has
no value (a claim with no value does not hold). `a < b < c` is refused.
`within(a, b, tol)` is true when `a` and `b` differ by at most `tol`. A
model function named `within` comes first ([chapter 2](2-parts.md#kinds-of-names)).
