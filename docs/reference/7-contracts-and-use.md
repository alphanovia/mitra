# 7. Contracts and use

From [examples/language/contracts.mitra](../../examples/language/contracts.mitra).

## Contracts

A **contract** says what several functions promise alike, as a Rust
trait. Its claims are written once, and hold of every function that
fits it.

```mitra
contract Monotone<T: Number> {
    fn f(x: T) -> y: T;
    claim rises(a: T, b: T): !(a <= b) || f(a) <= f(b);
}
```

`impl` says a function fits it:

```mitra
    impl Monotone<rational> for with_tax;
```

`check` then reads `rises` of `with_tax` (A005 when the function breaks
it). When every impl of a contract, two or more, breaks one of its
claims, A005 is said once, at the contract (`Monotone::rises`), listing
where each breaks it: the claim is the first thing to look at. `T:
Number` means `T` is `integer` or `rational`.

A part whose methods fulfil a contract writes them in a block, `impl
Name { … }`, inside it, one block per contract. It is Rust's `impl Name
for Part { … }`, with no `for`: the part the block sits in is the type.
From [examples/language/bounds.mitra](../../examples/language/bounds.mitra):

```mitra
subject Crate {
    record { light: bool }
    impl Weighed {
        fn weight(self) -> w: integer { if self.light { 1 } else { 3 } }
    }
}
```

A method in the block is still the part's, at the part's path:
`Crate::weight`, called `c.weight()`, tied and blamed as any. A method
that fulfils no contract is written in the part, outside any block. A
block that misses a method of its contract, or writes a function the
contract does not have, does not fit it (M020).

## Associated types and bounds

A contract may leave a type to each part that fulfils it, as Rust's
associated types: `type Op;` in the contract, `Self::Op` in its
functions, and `type Op = integer;` in the part's block. From
[examples/language/bounds.mitra](../../examples/language/bounds.mitra):

```mitra
contract Language {
    type Op;
    fn arity(self, op: Self::Op) -> n: integer;
}
```

```mitra
subject Small {
    record { widest: integer }
    impl Language {
        type Op = integer;
        fn arity(self, op: integer) -> n: integer { if op < self.widest { op } else { self.widest } }
    }
}
```

An impl names each associated type once, and its functions must then
take and give what the contract's do (M020). `Self::Op` may also sit inside a
generic type of std: here the impl's `first` gives `Result<integer,
integer>`.

```mitra
contract Pick {
    type Op;
    fn first(self) -> r: Result<Self::Op, integer>;
}
subject One {
    record { v: integer }
    impl Pick {
        type Op = integer;
        fn first(self) -> r: Result<integer, integer> { Result::Ok(self.v) }
    }
}
```

A contract with methods **bounds** a type parameter: `L: Language` says `L`'s part says `impl
Language`. The body may call the contract's methods on an `L`,
`l.arity(o)`, and nothing else; `L::Op` is the type that part names,
and the method's `Self::Op`, called on an `L`, is read as `L::Op`.

```mitra
    fn total<L: Language>(l: L, ops: [L::Op]) -> n: integer {
        ops.fold(n: 0) { o -> n + l.arity(o) }
    }
```

At a call, `L` is read as any parameter is, and `L::Op` from the
part's impl: `total(Small { widest: 2 }, ops)` reads `L` as `Small` and
`L::Op` as `integer`, and calls `Small::arity`. A part with no `impl
Language`, or a parameter of the caller's not bound by it, is P020.
Mitra converts nothing: `L::Op` and `integer` are two types until `L`
is known.

`total` is checked once, at stand-ins ([chapter 3](3-functions.md#type-parameters)):
`L`, and `L::Op`, each a small enum of its own, and `arity` opaque there,
`L.Language.arity` in `mitra trace`. A call whose arguments give `L::Op`
another type than the impl names is P021, at the call.

A contract's claim may be over `Self`, the part that fulfils it. It is
read of each such part, and, when it speaks of one call of the
function on its own arguments, it is also all a bounded body knows of
that call at the stand-in:

```mitra
contract Weighed {
    fn weight(self) -> w: integer;
    claim positive(x: Self): Weighed::weight(x) >= 1;
}
```

```mitra
    fn heavier<X: Weighed>(x: X) -> w: integer { x.weight() + 1 } where {
        claim more: w >= 2;
    }
```

`more` holds given `positive` (hint A010). A claim over two calls,
`f(a) <= f(b)`, is read of each part but says nothing of one call. A
contract implemented by plain functions, `impl Monotone<rational> for
with_tax`, bounds nothing: that needs functions as values, not in the
language yet.

## A contract that extends another

`contract Reading: Standard { … }` extends `Standard`, as Rust's
supertraits: whatever fulfils `Reading` fulfils `Standard`, and says
`impl Standard` too (M037). A type bounded by `Reading` has the
functions and types of both, and is taken where a `Standard` is. A law
may relate their functions; it names each by either contract. From
[examples/language/quantifier.mitra](../../examples/language/quantifier.mitra):

```mitra
contract Standard {
    type Op;
    fn width(self, op: Self::Op) -> w: integer;
}
```

```mitra
contract Reading: Standard {
    fn cost(self, op: Self::Op) -> c: integer;
    claim within(r: Self, o: Self::Op): Reading::cost(r, o) <= Standard::width(r, o);
}
```

A part fulfils each in its own block. The block of `Reading` names no
`type Op`: it is the one the part's `impl Standard` names.

```mitra
    impl Standard {
        type Op = integer;
        fn width(self, op: integer) -> w: integer { op + 1 }
    }
```

```mitra
    impl Reading {
        fn cost(self, op: integer) -> c: integer { op }
    }
```

```mitra
    fn cost_of<R: Reading>(r: R, o: R::Op) -> c: integer { r.cost(o) } where {
        claim bounded: c <= width_of(r, o);
    }
```

At the stand-in, `R`'s `width` is one function whichever bound reads
it, `R.Standard.width`, so `bounded` holds by `within`. A law over two
calls of one function, `rises`'s `f(a) <= f(b)`, is a promise of each
call for every value of the other: `all b: T { !(x <= b) || y <= f(b) }`.

## Use

Every part, record, enum and contract of the project is known by its
name in every file, with no `use`, as everything in one Swift module or
one Go package is. A function of another part is written whole:
`Prices::with_tax(a)`. A `use` only lets a name be written alone:

```mitra
subject Shop {
    use Prices::with_tax;
```

`use Prices::{with_tax, or_zero};` names several, `use Prices::*;` and
`use Prices;` all of its functions. A part needs no `use` for its own
names. A `use` is how a name is read, not a claim: the links between
parts are the calls, which blame follows. A `use` that changes nothing
is A028.

The project is every `.mitra` file under its root: the folder of
`mitra.toml`, up from the model's folder, else the root of the git work
tree, else that folder. What the root's `.gitignore` leaves out is not
read, nor what `exclude` in `[project]` of `mitra.toml` leaves out (the
same lines: `exclude = ["experiments"]`), nor a folder with its own
`mitra.toml`: another project. A file is
read when the model names a part it declares. A folder is a name space:
its files may each hold a piece of one part. When two folders declare a
part, `from` names the one meant, by the end of its path, whole names
only:

```text
    use Store from "memory";        // memory/store.mitra
    use Store::get from "memory/store";  // the same folder: `Store` is read whole
```

Two folders and no `from` is P014; a `use` naming a part no file declares,
P010.

## The standard model

`std` is Mitra's own small model, shipped in the binary, one more folder
of the project. It holds two data parts, as in Rust's core library,
a part for each machine type, `u8` to `i64`, with its `try_from`: an
integer narrowed to that type, as Rust's `u8::try_from(x)`; and a
program's input and output (next section):

```text
subject enum Option<T> { None, Some(T) }
subject enum Result<T, E> { Ok(T), Err(E) }
subject record OutOfRange { value: integer, lowest: integer, highest: integer }
subject u8 { fn try_from(x: integer) -> r: Result<u8, OutOfRange>; }   // … to i64
```

`u8::try_from(300)` is
`Err(OutOfRange { value: 300, lowest: 0, highest: 255 })`: the error says
what did not fit and where it had to be. As every part of the project,
`Option`, `Result` and the rest of `std` need no `use`, as Rust's prelude.
A part of the project named as one of `std` makes that name P014: name
the one meant with `from "std"`.

```mitra
    fn or_zero(p: Option<rational>) -> q: rational {
        match p { Some(x) => x, None => 0.0 }
    } where {
        fact (Some(3.0)) -> 3.0;
        fact (None) -> 0.0;
    }
```

## A program: `main`, and its input and output

A model of a whole program names its **entry**, `main`, as Rust's
`fn main`. It takes the command line and gives how the program ended,
std's `Exit`, as Rust's `std::process::ExitCode`:

```text
subject enum Exit { Success, Failure(u8) }
```

`main` is a function of a subject, with a body; a model has one. It may
sit in the part that holds the others, beside its parts, as Rust's
`main` sits at its crate's root. Its body **picks the environments the
program runs in**. From [examples/wc/wc.mitra](../../examples/wc/wc.mitra):

```mitra
    fn main(args: [[~char]]) -> exit: Exit { run(Terminal {}, args) }
```

What a program does to the outside world is std's, each a contract
and the environment of the operating system that fulfils it:

```text
contract Stdio { fn read_all(self) -> t: [~char];
                 fn write(self, t: [~char]) -> r: Result<(), IoError>;
                 fn write_error(self, t: [~char]) -> r: Result<(), IoError>; }
contract Fs    { fn read(self, path: [~char]) -> r: Result<[~char], IoError>;
                 fn write(self, path: [~char], t: [~char]) -> r: Result<(), IoError>; }
contract Clock { fn now(self) -> t: integer; }          // ms since 1970-01-01 UTC
environment Terminal    { record { } impl Stdio { … } }
environment Disk        { record { } impl Fs { … } }
environment SystemClock { record { } impl Clock { … } }
subject enum IoError { NotFound, Denied, System([~char]) }
```

The rest of the program is written against the contract, a bound, not
the environment: then a test plays the streams, and `main` alone says
they are the system's.

```mitra
    fn run<S: Stdio>(io: S, _args: [[~char]]) -> exit: Exit {
        let n = lines(io.read_all());
        match io.write(shown(n)) {
            Ok(_u) => Exit::Success,
            Err(_e) => {
                let _said = io.write_error("wc: cannot write the count\n");
                Exit::Failure(1)
            }
        }
    }
```

An evals block plays `Terminal` as any environment, here stubbed by
its givens, and its tests call `main` as the system would
([chapter 2](2-parts.md#evals-scenarios-in-given-when-then)):

```mitra
        test cannot_print {
            given Terminal::read_all(_) -> "a";
            given Terminal::write(_, "1\n") -> Err(IoError::Denied);
            given Terminal::write_error(_, _) -> Ok(());
            when let e = Wc::main([]);
            then e == Exit::Failure(1);
            then once Terminal::write_error(_, _);
        }
```

A `match` on what may fail that gives an `Exit::Failure` keeps the
failure (no A020): `Exit` is a program's failure as `Result` is a
call's. A `main` of another shape, of an environment, or with no body
is M041. Each part may have its `main`: each is a program, named after
its part (`Server` is `server`, `HttpServer` is `http-server`), on the
library the model's other parts are ([`generate`](8-commands.md#generate)).
Two that would take one name are M042. A law of `Fs` over two calls in turn, a read
giving what was last written, is not yet written in the language.
