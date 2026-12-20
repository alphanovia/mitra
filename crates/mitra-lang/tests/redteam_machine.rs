//! Red team of simulation.rs on the dry run (2026-11-28): machine
//! integers under each `[model]` setting. A differential fuzz: each
//! random body over two `i8` (or `u8`) inputs is read by `Exact` at
//! every point of a box and compared with the same arithmetic done
//! here in `i128`; and `Ranges`, read on the box, must cover every
//! value `Exact` gives in it (S5).

mod common;

use common::Rng;
use mitra_lang::check::check;
use mitra_lang::expression::eval;
use mitra_lang::model::calls;
use mitra_lang::parse::parse;
use mitra_lang::simulation::{
    call_at, covers, Arithmetic, Bounds, Division, Exact, Machine, Numbers, Overflow, Ranges, Rational, Type, Value,
};
use num_bigint::BigInt;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug)]
enum E {
    A,
    B,
    Lit(i128),
    Neg(Box<E>),
    Bin(char, Box<E>, Box<E>),
    If(Box<E>, Box<E>, Box<E>, Box<E>),
}

fn gen(r: &mut Rng, depth: usize, signed: bool) -> E {
    if depth == 0 || r.below(4) == 0 {
        return match (r.below(4), signed) {
            (0, _) => E::A,
            (1, _) => E::B,
            (_, true) => E::Lit(r.below(9) as i128 - 4),
            (_, false) => E::Lit(r.below(5) as i128),
        };
    }
    match r.below(8) {
        0 => E::Neg(Box::new(gen(r, depth - 1, signed))),
        1 => E::If(
            Box::new(gen(r, depth - 1, signed)),
            Box::new(gen(r, depth - 1, signed)),
            Box::new(gen(r, depth - 1, signed)),
            Box::new(gen(r, depth - 1, signed)),
        ),
        k => E::Bin(
            ['+', '-', '*', '/', '%', '+'][k - 2],
            Box::new(gen(r, depth - 1, signed)),
            Box::new(gen(r, depth - 1, signed)),
        ),
    }
}

fn text(e: &E) -> String {
    match e {
        E::A => "a".into(),
        E::B => "b".into(),
        E::Lit(n) if *n < 0 => format!("({n})"),
        E::Lit(n) => n.to_string(),
        E::Neg(x) => format!("(0 - {})", text(x)),
        E::Bin(op, x, y) => format!("({} {op} {})", text(x), text(y)),
        E::If(p, q, x, y) => format!("if {} < {} {{ {} }} else {{ {} }}", text(p), text(q), text(x), text(y)),
    }
}

struct How {
    signed: bool,
    /// `integer`, unbounded: no overflow at all.
    int: bool,
    overflow: Overflow,
    division: Division,
}

impl How {
    fn range(&self) -> (i128, i128) {
        if self.int {
            return (i128::MIN / 4, i128::MAX / 4);
        }
        match self.signed {
            true => (-128, 127),
            false => (0, 255),
        }
    }
    fn kept(&self, n: i128) -> Option<i128> {
        let (lo, hi) = self.range();
        if (lo..=hi).contains(&n) {
            return Some(n);
        }
        match self.overflow {
            Overflow::Fail => None,
            Overflow::Clamp => Some(n.clamp(lo, hi)),
            Overflow::Wrap => Some((n - lo).rem_euclid(hi - lo + 1) + lo),
        }
    }
    fn eval(&self, e: &E, a: i128, b: i128) -> Option<i128> {
        self.at(e, a, b, true)
    }
    /// The value; `m` when the place wants the machine type. Literals
    /// settle to the type their place wants (an expression of literals
    /// alone in a place that wants none is an `integer`, unbounded).
    fn at(&self, e: &E, a: i128, b: i128, m: bool) -> Option<i128> {
        let kept = |n: i128, m: bool| if m { self.kept(n) } else { Some(n) };
        match e {
            E::A => Some(a),
            E::B => Some(b),
            // A literal past its type is refused by check: never here.
            E::Lit(n) => Some(*n),
            E::Neg(x) => {
                let m = m || machine(x);
                kept(-self.at(x, a, b, m)?, m)
            }
            E::Bin(op, x, y) => {
                let m = m || machine(x) || machine(y);
                let (x, y) = (self.at(x, a, b, m)?, self.at(y, a, b, m)?);
                let n = match op {
                    '+' => x + y,
                    '-' => x - y,
                    '*' => x * y,
                    '/' | '%' if y == 0 => return None,
                    '/' => match self.division {
                        Division::TowardZero => x / y,
                        Division::Floor => floor(x, y),
                    },
                    // `MIN % -1`: its quotient is past the type, no value
                    // when overflow fails, as Rust's `%` panics there.
                    _ if m && self.overflow == Overflow::Fail && self.kept(x / y).is_none() => return None,
                    _ => match self.division {
                        Division::TowardZero => x % y,
                        Division::Floor => x - floor(x, y) * y,
                    },
                };
                kept(n, m)
            }
            E::If(p, q, x, y) => {
                let c = machine(p) || machine(q);
                match self.at(p, a, b, c)? < self.at(q, a, b, c)? {
                    true => self.at(x, a, b, m),
                    false => self.at(y, a, b, m),
                }
            }
        }
    }
}

/// Whether `e` reads an input: then it is of the machine type.
fn machine(e: &E) -> bool {
    match e {
        E::A | E::B => true,
        E::Lit(_) => false,
        E::Neg(x) => machine(x),
        E::Bin(_, x, y) => machine(x) || machine(y),
        E::If(_, _, x, y) => machine(x) || machine(y),
    }
}

fn floor(x: i128, y: i128) -> i128 {
    let q = x / y;
    if (x % y != 0) && ((x < 0) != (y < 0)) { q - 1 } else { q }
}

#[test]
fn floor_division_here_is_floor() {
    let how = How { signed: true, int: false, overflow: Overflow::Fail, division: Division::Floor };
    let div = |x, y| how.at(&E::Bin('/', Box::new(E::Lit(x)), Box::new(E::Lit(y))), 0, 0, false);
    let rem = |x, y| how.at(&E::Bin('%', Box::new(E::Lit(x)), Box::new(E::Lit(y))), 0, 0, false);
    assert_eq!((div(7, 2), div(-7, 2), div(7, -2), div(-7, -2)), (Some(3), Some(-4), Some(-4), Some(3)));
    assert_eq!((rem(7, 2), rem(-7, 2), rem(7, -2), rem(-7, -2)), (Some(1), Some(1), Some(-1), Some(-1)));
}

fn int(v: &Value) -> Option<i128> {
    match v {
        Value::Fixed(_, n) | Value::Int(n) => i128::try_from(n).ok(),
        _ => None,
    }
}

fn run(rounds: usize, seed: u64) -> (usize, Vec<String>) {
    let mut r = Rng::new(seed);
    let mut bad = Vec::new();
    let mut read = 0;
    for round in 0..rounds {
        let how = How {
            signed: round % 3 != 1,
            int: round % 3 == 2,
            overflow: [Overflow::Fail, Overflow::Wrap, Overflow::Clamp][r.below(3)],
            division: [Division::TowardZero, Division::Floor][r.below(2)],
        };
        let ty = match (how.int, how.signed) {
            (true, _) => "integer",
            (_, true) => "i8",
            _ => "u8",
        };
        let e = gen(&mut r, 4, how.signed);
        let body = text(&e);
        let src = format!("subject s {{ fn f(a: {ty}, b: {ty}) -> r: {ty} {{ {body} }} }}");
        let Ok(mut model) = parse(&src) else {
            if std::env::var_os("SHOW").is_some() { eprintln!("parse: {src}"); }
            continue;
        };
        if !check(&model).is_empty() {
            if std::env::var_os("SHOW").is_some() { eprintln!("check: {src} {:?}", check(&model)[0].message); }
            continue;
        }
        model.arithmetic = Arithmetic { overflow: how.overflow, division: how.division };
        let Ok(library) = calls(&model) else { continue };
        let library = Arc::new(library);
        read += 1;
        let m = Machine { signed: how.signed, bits: 8 };
        let numbers = if how.int { Numbers::Int } else { Numbers::Fixed(m) };
        let of = if how.int { Type::Int } else { Type::Machine(m) };
        let fixed = |n: i128| match how.int {
            true => Value::Int(BigInt::from(n)),
            false => Value::Fixed(m, BigInt::from(n)),
        };
        let (lo, hi) = if how.int { (-20, 20) } else { how.range() };
        // A box: small, at an end of the type or in the middle.
        let start = |r: &mut Rng| match r.below(3) {
            0 => lo,
            1 => hi - 7,
            _ => lo + r.below((hi - lo - 7) as usize) as i128,
        };
        let (a0, b0) = (start(&mut r), start(&mut r));
        let (a1, b1) = (a0 + r.below(8) as i128, b0 + r.below(8) as i128);
        let mut exacts = Vec::new();
        for a in a0..=a1 {
            for b in b0..=b1 {
                let (call, values) = call_at("s::f", &[fixed(a), fixed(b)]);
                let exact = Exact { calls: library.clone(), log: Default::default(), run: Default::default() };
                let got = eval(&exact, &values, &call);
                let want = how.eval(&e, a, b);
                let got_n = got.as_ref().ok().and_then(int);
                if got_n != want {
                    bad.push(format!(
                        "{src} under {:?}/{:?} at a = {a}, b = {b}: Exact {got:?}, by hand {want:?}",
                        how.overflow, how.division
                    ));
                }
                exacts.push(got);
            }
        }
        let (call, _) = call_at("s::f", &[fixed(a0), fixed(b0)]);
        let span = |x: i128, y: i128| Bounds::between(numbers, Rational::integer(x), Rational::integer(y)).unwrap();
        let bounds: BTreeMap<String, Bounds> =
            [("#0".to_string(), span(a0, a1)), ("#1".to_string(), span(b0, b1))].into_iter().collect();
        let got = eval(&Ranges { calls: library.clone() }, &bounds, &call);
        for x in &exacts {
            if !covers(&of, &got, x) {
                bad.push(format!(
                    "{src} under {:?}/{:?} on a in {a0}..={a1}, b in {b0}..={b1}: Ranges {got:?} misses Exact {x:?}",
                    how.overflow, how.division
                ));
                break;
            }
        }
    }
    (read, bad)
}

// mitra: supports simulation::arithmetic
#[test]
fn machine_arithmetic_agrees_with_rust_and_bounds_cover_it() {
    let rounds = std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(600);
    let (read, bad) = run(rounds, 11);
    assert!(read > 300, "only {read} bodies read");
    assert!(bad.is_empty(), "{} of {read}:\n{}", bad.len(), bad.join("\n"));
}

/// Whole numbers beside a machine integer are of its type in a tuple's
/// item too (`(k + 1, j)` in an `until`), and inside a variant written in
/// a fact (`Some(4)` of an `Option<i64>`): found moving the assistant's
/// model to `i64` (2026-12-19).
#[test]
fn whole_numbers_take_the_machine_type_in_tuples_and_variants() {
    let text = "subject P {\n    fn f(turns: i64) -> n: i64 {\n        until((k: i64::narrow(1), j: 0), k >= turns) { (k + 1, j) }.k\n    } where {\n        examples { (3) -> 3 }\n    }\n    fn g(t: [~char]) -> c: Option<i64> where {\n        examples { (\"a\") -> Option::Some(4), (\"b\") -> Option::None }\n    }\n}";
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check(&model), vec![]);
    let (_, findings) = mitra_lang::agree::agree(&model, &Default::default());
    assert!(findings.is_empty(), "{findings:?}");
}

/// A record known in part, `Tests { run: 3, .. }`, holds its whole
/// numbers as the machine type of its fields, as a whole record does
/// (the factory's rows on `i64`, 2026-12-20).
#[test]
fn whole_numbers_take_the_machine_type_in_records_known_in_part() {
    let text = "subject record Tests { run: i64, failed: i64, .. }\nsubject P {\n    fn ok(t: Tests) -> b: bool { t.failed == 0 } where {\n        examples { (Tests { run: 3, failed: 0, .. }) -> true, (Tests { run: 3, failed: 1, .. }) -> false }\n    }\n}";
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(check(&model), vec![]);
}
