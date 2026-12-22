// Verus trial 3: Subjective Logic's product, `times` of numbers.rs.
//
// The crate computes on `f64`, which rounds. The proof is on exact
// reals, as the model's `rational`: it shows the formula, not the
// rounding (`float::near` stays a promise of the environment).
use vstd::prelude::*;

verus! {

pub struct Belief { pub b: real, pub d: real, pub u: real, pub a: real }

pub open spec fn opinion(x: Belief) -> bool {
    &&& 0real <= x.b && 0real <= x.d && 0real <= x.u
    &&& x.b + x.d + x.u == 1real
    &&& 0real <= x.a <= 1real
}

pub open spec fn times(x: Belief, y: Belief) -> Belief {
    let k = 1real - x.a * y.a;
    let (b, u) = if k > 0real {
        (
            x.b * y.b + ((1real - x.a) * y.a * x.b * y.u + x.a * (1real - y.a) * x.u * y.b) / k,
            x.u * y.u + ((1real - y.a) * x.b * y.u + (1real - x.a) * x.u * y.b) / k,
        )
    } else {
        (x.b * y.b, x.u * y.u + x.b * y.u + x.u * y.b)
    };
    Belief { b, d: x.d + y.d - x.d * y.d, u, a: x.a * y.a }
}

proof fn product(p: real, q: real)
    requires 0real <= p, 0real <= q,
    ensures 0real <= p * q,
{
    assert(0real <= p * q) by (nonlinear_arith) requires 0real <= p, 0real <= q;
}

// n / k, with k more than 0, as the one number that times k gives n.
proof fn quotient(n: real, k: real)
    requires 0real < k,
    ensures (n / k) * k == n, 0real <= n ==> 0real <= n / k,
{
    assert((n / k) * k == n) by (nonlinear_arith) requires 0real < k;
    assert(0real <= n ==> 0real <= n / k) by (nonlinear_arith) requires 0real < k;
}

// numbers::times::in_unit, which `mitra check` leaves unknown; and that
// the three add to 1, which the model does not claim yet.
proof fn times_holds(x: Belief, y: Belief)
    requires opinion(x), opinion(y),
    ensures opinion(times(x, y)), times(x, y).d <= 1real, times(x, y).b <= 1real, times(x, y).u <= 1real,
{
    let (xa, ya) = (x.a, y.a);
    let k = 1real - xa * ya;
    let (bu, ub) = (x.b * y.u, x.u * y.b);
    product(xa, ya); product(1real - xa, ya); product(xa, 1real - ya); product(1real - xa, 1real - ya);
    product(x.b, y.b); product(x.u, y.u); product(x.b, y.u); product(x.u, y.b);
    product(x.d, y.d); product(1real - x.d, y.d);
    let (p, q) = ((1real - xa) * ya, xa * (1real - ya));
    // xa * ya is at most 1, as (1 - xa) * ya and xa * ya add to ya.
    spread(xa, ya);
    spread(ya, xa);
    assert(xa * ya == ya * xa) by (nonlinear_arith);
    assert(p + xa * ya == ya);
    assert(q == (1real - ya) * xa) by (nonlinear_arith) requires q == xa * (1real - ya);
    assert(q + xa * ya == xa);
    assert(0real <= k);
    product(p, bu); product(q, ub); product(1real - ya, bu); product(1real - xa, ub);
    let n1 = (1real - xa) * ya * x.b * y.u + xa * (1real - ya) * x.u * y.b;
    let n2 = (1real - ya) * x.b * y.u + (1real - xa) * x.u * y.b;
    group(p, x.b, y.u); group(q, x.u, y.b); group(1real - ya, x.b, y.u); group(1real - xa, x.u, y.b);
    assert(n1 == p * bu + q * ub);
    assert(n2 == (1real - ya) * bu + (1real - xa) * ub);
    // Together they share out `bu + ub`, and nothing else.
    share(p, 1real - ya, bu); share(q, 1real - xa, ub); share2(k, bu, ub);
    assert(p + (1real - ya) == k);
    assert(q + (1real - xa) == k);
    assert(n1 + n2 == k * (bu + ub));
    // Not disbelieved is both not disbelieved.
    let d = x.d + y.d - x.d * y.d;
    spread(x.d, y.d);
    assert(0real <= d);
    share(x.b, x.u, y.b); share(x.b, x.u, y.u);
    share2(x.b + x.u, y.b, y.u);
    assert(x.b * y.b + x.u * y.u + bu + ub == (x.b + x.u) * (y.b + y.u));
    assert((1real - x.d) * (1real - y.d) == 1real - d) by (nonlinear_arith) requires d == x.d + y.d - x.d * y.d;
    assert(x.b + x.u == 1real - x.d && y.b + y.u == 1real - y.d);
    if k > 0real {
        quotient(n1, k); quotient(n2, k);
        share(n1 / k, n2 / k, k);
        same(n1 / k + n2 / k, bu + ub, k);
    }
}

// Laws of `*` the solver is told one at a time.
proof fn spread(a: real, b: real)
    ensures (1real - a) * b == b - a * b,
{ assert((1real - a) * b == b - a * b) by (nonlinear_arith); }
proof fn group(a: real, b: real, c: real)
    ensures a * b * c == a * (b * c),
{ assert(a * b * c == a * (b * c)) by (nonlinear_arith); }
proof fn share(a: real, b: real, c: real)
    ensures (a + b) * c == a * c + b * c,
{ assert((a + b) * c == a * c + b * c) by (nonlinear_arith); }
proof fn share2(a: real, b: real, c: real)
    ensures a * (b + c) == a * b + a * c,
{ assert(a * (b + c) == a * b + a * c) by (nonlinear_arith); }
proof fn same(a: real, b: real, k: real)
    requires 0real < k, a * k == k * b,
    ensures a == b,
{ assert(a == b) by (nonlinear_arith) requires 0real < k, a * k == k * b; }

fn main() {}

} // verus!
