# Verus trial (2026-12-22)

Can a prover of Rust code, [Verus](https://github.com/verus-lang/verus),
hold the core of Mitra better than Mitra's own checks do? Four small
files, outside the crates: nothing in Mitra depends on them.

| File | What it proves, for every input | Is it the crate's own code? |
|---|---|---|
| `state.rs` | the five claims of `told`, `and`, `join`, `negate` in `judgement.mitra` | yes, `impl State` copied word for word |
| `arithmetic.rs` | the six claims of `divide` and `kept` in `simulation.mitra`, and that wrapping moves a number by whole turns | no: written again on Verus's own `int`, as Verus cannot read `num-bigint` |
| `times.rs` | `times::in_unit` in `numbers.mitra`, which `mitra check` leaves unknown, and that belief, disbelief and uncertainty still add to 1 | no: on exact reals, where the crate rounds (`f64`) |
| `rests.rs` | keeping only the smallest rests changes nothing of what follows; `all_of` follows exactly where every side does; nothing follows from nothing | no: what the functions mean on sets, as Verus cannot read `BTreeSet` |

Every file is proved: 7, 8, 20 and 7 obligations, none failed, one to
two seconds each. Nothing is assumed (`assume`, `admit`, `external_body`
appear nowhere).

## What a proof here says of Mitra

- `state.rs` speaks of the real code, as long as the copy stays one.
- The other three speak of the formula. A test then ties the code to it:
  `dogfood_whole_numbers_everywhere` (crates/mitra-lang/tests/dogfood.rs)
  and `rests_mean_what_follows` (crates/mitra-lang/src/judgement.rs)
  read the same statements on the code, over small worlds;
  `tests::a_product_stays_an_opinion` (crates/mitra-lang/src/numbers.rs)
  does for `times`, within a millionth of a millionth.
- `mitra explain` does not read any of this: no promise is stronger for
  it. It reads the proofs of the Rust `mitra generate` writes
  (examples/proved).

## To run

Verus's release 0.2026.12.20.7c69201, which goes with `vstd`
0.0.0-2026-12-20-0236, built from source with its Rust 1.100.1, and z3
4.16.0:

```text
git clone --branch release/0.2026.12.20.7c69201 https://github.com/verus-lang/verus && cd verus/source
cargo build --release
PATH=$PWD/target-verus/release:$PATH VERUS_Z3_PATH=/path/to/z3 \
    cargo-verus build --release --manifest-path vstd/Cargo.toml
VERUS_Z3_PATH=/path/to/z3 target-verus/release/verus state.rs
```

The build took seven minutes, then four for its library, on this machine;
a proof, one to two seconds.

With `cargo-verus` on the `PATH` and `VERUS_Z3_PATH` set, the proofs of the
Rust Mitra writes are played, bugs planted in it included:

```text
cargo test --release --test real -- --ignored
```
