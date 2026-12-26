# Getting started

You need Rust (`cargo`). Everything below runs from a clone of this
repository.

## 1. Build Mitra

```text
cargo build --release
export PATH="$PWD/target/release:$PATH"
mitra check examples/div/model.mitra
```

```text
check: well formed; agree: 9 comparisons, 9 hold, 0 findings
```

## 2. The example project

`examples/div` is a tiny Rust project with a model beside it:

```text
examples/div/
  model.mitra       the model: what div should do
  src/lib.rs        the code, tied to the model, and three tests
  evidence.mitra    evidence written by hand: a review, a measurement
  tied.mitra        the same model, tied from the store instead of the code
  tied.store.mitra  that tie: `tie calc::div at "src/lib.rs/div";`
  mitra.toml        marks the project's root (empty: default settings)
  Cargo.toml
```

Open [model.mitra](../examples/div/model.mitra). It says that `div`
takes two integers and gives `q`, with a claim `spec` (what `q` is) and
four facts. Open [src/lib.rs](../examples/div/src/lib.rs): the line
`// mitra: implements calc::div` ties the Rust function to the model,
and each `// mitra: measures calc::div (6, 2) -> 3` says what a test
measures.

## 3. Check the model

`mitra check` reads the model alone. It runs each fact against each
claim, and the claims against each other.

```text
cd examples/div
mitra check model.mitra
```

```text
check: well formed; agree: 9 comparisons, 9 hold, 0 findings
```

Try breaking it: change the fact `(6, 2) -> 3` to `(6, 2) -> 4` and
check again. Mitra finds that the fact breaks the claim `spec`
(finding A003). Put it back.

## 4. Explain the tests

Ask Mitra whether the model explains the tests. It runs them
(`cargo test`) and reads what they printed:

```text
mitra explain model.mitra --code src
```

Each line is a verdict on one thing the model says:

```text
explained fragile correct(calc::div, (6, 2)) 0.67 (b 0.33, d 0.00, u 0.67: 1 for, 0 against, test:tests::div_by_two)
unsupported  calc::divides 0.50 (b 0.00, d 0.00, u 1.00: 1 for, 0 against, 1 link to review, test:tests::div_by_two)
assumed      calc::inputs 0.50 (b 0.00, d 0.00, u 1.00: 0 for, 0 against)
…
ask[X012]: Mitra takes that (calc::div::spec, calc::inputs) together give `calc::divides` as written, with no review: what rests on it is unsupported; review the link
 --> calc::divides
  = help: once reviewed, write in the store `review calc::divides from holds by "human:<name>" at "ada2ee";`

explain: 17 propositions, 12 explained, 1 assumed, 0 contradicted, 4 unsupported (2 waiting on a review); 0 findings, 0 hints, 1 reviews asked
```

- **explained**: the evidence supports it. Here, one passing test says
  `div(6, 2)` is right.
- **unsupported**: a piece of it is only our word. The promise `divides`
  rests on a claim the tests agree with, and no one yet read that the
  claim gives the promise: the line says "1 link to review". That is not
  an error, it is a place where trust is missing.
- **assumed**: it speaks of the world, which we can't change, only look
  at again. `inputs` is what whoever calls must give.
- **contradicted**: the evidence goes against it.

The `ask[X012]` line before the summary is a statement only a person
can settle: that `div::spec` and `inputs` together really give the
ensure `divides`. It shows the review line to write in the store once
you have checked it.

What is explained also shows a **strength**. Write that
review, and the line of the promise reads `explained fragile calc::divides 0.50 (…
given `calc::inputs` …)`: it holds given `inputs`, and is no surer than
that, as nothing else shows it. Fragile, firm and strong are names for
ranges of the number; the `ask[X023]` line writes the next piece of
evidence that would raise it, here a scenario of its own
([chapter 5](reference/5-ties-and-evidence.md#strength-fragile-firm-strong)).

The number after the verdict is how sure that verdict is, from 0 to 1. One
test gives 0.67; more tests at the same point raise it. The numbers in
brackets are explained in [the reference](reference/1-ideas.md#trust-numbers).

## 5. Break the code, and blame

Change `a / b` to `a / b + 1` in `src/lib.rs`, and ask Mitra again:

```text
mitra explain model.mitra --code src
mitra blame model.mitra --code src
```

Two tests fail. `explain` now says `contradicted` for the tie, the
claim `spec`, and the promise `divides` that rests on it. `blame` lists the ways out of the contradiction, most
doubtful first:

```text
diagnosis 1 (doubt 0.25): drop calc::div at src/lib.rs/div (only the model says it); calc::div::everywhere (only the model says it)
diagnosis 2 (doubt 0.25): drop calc::div at src/lib.rs/div (only the model says it); calc::div::spec (only the model says it)
diagnosis 3 (doubt 0.11): drop measurements::0 (test:tests::div_by_two, did not see calc::div::q = 3); measurements::2 (test:tests::div_by_three, did not see calc::div::q = 3)
…
```

Diagnosis 1 reads: the code at `src/lib.rs/div` is probably not the
model's `div`, or the model's own `spec` is wrong too. Diagnosis 3 is
the other way out: the two tests are wrong. Mitra ranks the tie first because only the model says it, while
each test is a run. Put the code back.

## 6. Evidence written by hand

Not all evidence is a Rust test. [evidence.mitra](../examples/div/evidence.mitra)
holds a review and a measurement someone took by hand, and took wrong.
Bo read the spec seeing a test pass, so the review is of the system; a
review that names no test and no tie counts for the model only:

```text
measure calc::div (7, 2) -> 4 by "human:ana";
review calc::div::spec holds by "human:bo" seeing "test:tests::div_by_two";
```

```text
mitra blame model.mitra --code src --store evidence.mitra
```

Blame doubts Ana's measurement first.

## 7. Your own project

The rest of this page takes a Rust project you already have, with the
tests it already has, from a first model to a bug found. The project is
a small shop; you find it finished in [examples/shop](../examples/shop).

```rust
pub struct Cart {
    pub items: u32,
    pub cents: u32,
}

pub fn shipping(cents: u32) -> u32 {
    if cents >= 5000 { 0 } else { 499 }
}

pub fn total(cart: &Cart) -> u32 {
    cart.cents + shipping(cart.cents)
}
```

**Write the model.** Add an empty `mitra.toml` beside `Cargo.toml`: it
marks the root of your project, where Mitra looks for `.mitra` files and
its settings ([chapter 8](reference/8-commands.md#mitratoml)). Then a file
`model.mitra`:

```mitra
subject record Cart { items: integer, cents: integer }

subject Shop {
    fn shipping(cents: integer) -> fee: integer {
        if cents >= 5000 { 0 } else { 499 }
    } where {
        claim free: cents < 5000 || fee == 0;
        claim capped: fee <= 499;
    }

    fn total(cart: Cart) -> t: integer { cart.cents + shipping(cart.cents) }

    ensure fair: "orders of 50.00 or more ship free, and nobody pays more than 4.99 for shipping"
        from (shipping::free, shipping::capped);
}
```

A **claim** says what must be true of every call. An **ensure** is what
the shop promises, in words, and the claims it rests on.

```text
mitra check model.mitra
check: well formed; agree: 3 comparisons, 3 hold, 0 findings
```

**Tie the code.** Above each item the model describes, say which one it
is: `// mitra: implements Cart`, `// mitra: implements Shop::shipping`,
`// mitra: implements Shop::total`. `mitra ties model.mitra --code src
--missing` lists the ties still to write.

**Let Mitra read your tests.** Add the test crate to `Cargo.toml`:

```toml
[dev-dependencies]
mitra = { git = "https://github.com/alphanovia/mitra", package = "mitra-rust-test" }
```

and one line to the module of your tests, which stay as they are:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use mitra::assert_eq;

    #[test]
    fn big_orders_ship_free() {
        assert_eq!(shipping(5000), 0);
    }

    #[test]
    fn total_adds_shipping() {
        let cart = Cart { items: 1, cents: 1000 };
        assert_eq!(total(&cart), 1499);
    }
}
```

`mitra::assert_eq!` asserts as Rust's does, and tells Mitra what the
call gave. For your own types, `Cart` here, it must know how to write a
value: put `#[cfg_attr(test, derive(mitra::Observe))]` above the type.
Mitra says so when it is missing (R019).

**Explain.**

```text
mitra explain model.mitra --code src
```

```text
ran `cargo test --no-fail-fast -- --show-output` in .: 3 tests, 3 passed, 0 failed, 0 ignored

evidence: 3 measurements, 1 reviews, 3 ties
unsupported  Shop::fair 0.50 (… 1 link to review, proved in the model …)
explained fragile correct(Shop::shipping, (5000)) 0.67 (… 1 for, 0 against, test:tests::big_orders_ship_free)
…
explain: 14 propositions, 12 explained, 0 assumed, 0 contradicted, 2 unsupported (2 waiting on a review); 0 findings, 0 hints, 1 reviews asked
```

Your three tests are three measurements, and the promise `fair` rests on
them. It is unsupported until you review that its two claims cover its
sentence (the `ask[X012]` gives the line to write), and then as strong
as the evidence below (the `ask[X023]` says what would raise it).

**Break it, and blame.** Write `>` for `>=` in `shipping`: an order of
exactly 50.00 now pays. One test fails, and Mitra says what that means:

```text
mitra explain model.mitra --code src
contradicted Shop::shipping::free 0.37 (…)
contradicted Shop::shipping at src/lib.rs/shipping 0.53 (…)
…

mitra blame model.mitra --code src
diagnosis 1 (doubt 0.17): drop Shop::shipping at src/lib.rs/shipping (only the model says it)
diagnosis 2 (doubt 0.17): drop measurements::2 (test:tests::big_orders_ship_free, saw Shop::shipping::fee = 499)
```

The first place to look is `shipping` in `src/lib.rs`: it is not the
`shipping` of the model any more. The other way out is that the test is
wrong. Put the code back.

A failed test that Mitra cannot set against the model comes before
everything else, with its place and what to do (R020): with the `use`
line left out, the same bug would say

```text
finding[R020]: the test `tests::big_orders_ship_free` failed, and nothing in the model explains it: it measured nothing; write `use mitra::assert_eq;` in its module, and Mitra reads what the calls it asserts on gave
 --> src/lib.rs:27
```

From here, the [language reference](reference/README.md) goes from the
big ideas to every form. The loop is always the same: write the model,
check it, tie the code, explain the tests, blame what disagrees.
