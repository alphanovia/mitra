// Verus trial 2: whole numbers, `Arithmetic` of simulation.rs.
//
// The crate computes on num-bigint's `BigInt`, which Verus cannot read.
// So `divide` and `kept` are written again here on Verus's own `int`,
// and what is proved is this copy, not the crate's code.
use vstd::prelude::*;

verus! {

pub enum Overflow { Fail, Wrap, Clamp }
pub enum Division { TowardZero, Floor }

pub open spec fn abs(n: int) -> int { if n < 0 { -n } else { n } }

// Rust's `/` and `%` round toward zero; Verus's `/` and `%` on `int`
// leave a remainder that is never negative.
pub open spec fn quotient(x: int, y: int) -> int {
    if (x < 0) == (y < 0) { abs(x) / abs(y) } else { -(abs(x) / abs(y)) }
}
pub open spec fn remainder(x: int, y: int) -> int {
    if x < 0 { -(abs(x) % abs(y)) } else { abs(x) % abs(y) }
}

pub open spec fn divide(d: Division, a: int, b: int) -> (int, int) {
    let (q, r) = (quotient(a, b), remainder(a, b));
    match d {
        Division::Floor if r != 0 && ((r < 0) != (b < 0)) => (q - 1, r + b),
        _ => (q, r),
    }
}

// simulation::divide::back, smaller, rounded: for every whole number.
proof fn divide_holds(d: Division, a: int, b: int)
    requires b != 0,
    ensures ({
        let (q, r) = divide(d, a, b);
        &&& a == b * q + r
        &&& abs(r) < abs(b)
        &&& r == 0 || match d {
            Division::TowardZero => (r < 0) == (a < 0),
            Division::Floor => (r < 0) == (b < 0),
        }
    }),
{
    let (x, y) = (abs(a), abs(b));
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(x, y);
    vstd::arithmetic::div_mod::lemma_mod_bound(x, y);
    let (q, m) = (x / y, x % y);
    assert(x == y * q + m);
    assert((-y) * q == -(y * q)) by (nonlinear_arith);
    assert(y * (-q) == -(y * q)) by (nonlinear_arith);
    assert((-y) * (-q) == y * q) by (nonlinear_arith);
    let (t, r) = (quotient(a, b), remainder(a, b));
    assert(a == b * t + r);
    assert(b * (t - 1) == b * t - b) by (nonlinear_arith);
}

pub open spec fn kept(o: Overflow, low: int, high: int, n: int) -> Option<int> {
    if low <= n <= high { Some(n) } else {
        match o {
            Overflow::Fail => None,
            Overflow::Clamp => Some(if n < low { low } else { high }),
            Overflow::Wrap => {
                let size = high - low + 1;
                Some(low + remainder(remainder(n - low, size) + size, size))
            }
        }
    }
}

// simulation::kept::inside, unchanged, fails_only_when_told; and, more
// than the model claims, that wrapping moves n by whole turns.
proof fn kept_holds(o: Overflow, low: int, high: int, n: int)
    requires low <= high,
    ensures
        kept(o, low, high, n) matches Some(v) ==> low <= v <= high,
        low <= n <= high ==> kept(o, low, high, n) == Some(n),
        kept(o, low, high, n) is None ==> o is Fail,
        o is Wrap ==> exists|turns: int| n == kept(o, low, high, n)->0 + #[trigger] ((high - low + 1) * turns),
{
    let size = high - low + 1;
    let off = n - low;
    divide_holds(Division::TowardZero, off, size);
    let (q, r) = (quotient(off, size), remainder(off, size));
    assert(off == size * q + r);
    divide_holds(Division::TowardZero, r + size, size);
    let (p, s) = (quotient(r + size, size), remainder(r + size, size));
    assert(r + size == size * p + s);
    assert(size * (q + p - 1) == size * q + size * p - size) by (nonlinear_arith);
    assert(size * 0 == 0);
    if low <= n <= high {
        assert(n == kept(o, low, high, n)->0 + size * 0);
    } else if o is Wrap {
        assert(kept(o, low, high, n)->0 == low + s);
        assert(n == kept(o, low, high, n)->0 + size * (q + p - 1));
    }
}

fn main() {}

} // verus!
