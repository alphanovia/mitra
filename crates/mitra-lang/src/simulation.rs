//! The simulation standard (`docs/design/core2.md`): truths, whole numbers,
//! reals and records, read two ways. `Exact` runs the model on inputs
//! and gives values. `Ranges` runs it on bounds of the inputs and gives
//! bounds every exact value lies in (Cousot and Cousot, 1977).
//!
//! Two operations bind a name: `let` and `all`. In both readings `let`
//! shares (S6): `let x = a; b` gives what `b` with `a` written in place
//! of `x` gives, so a fault of `a` counts only where `x` is read.
//! `(lo..hi).all(|x| p)` reads `p` at each number from `lo` to `hi - 1`
//! in turn, as `&&` does. By bounds, when both ends are one number each
//! it does the same; else it reads `p` once, with `x` anywhere the range
//! may reach, and allows true when the range may be empty.
//!
//! Numbers are of the world: a whole number is any integer and a real
//! is any ratio of two, both exact and unbounded. Nothing overflows;
//! the one fault is a division by zero.
//!
//! `Ranges` bounds `Exact` (the covering of `expression`), with γ given by
//! `covers`: for every checked expression, bounds that fit the inputs'
//! types and exact values in γ of them, the exact outcome is in γ of
//! the bounded one.
//!
//! A call names a function of the model by its path, `sun::light()`.
//! The standard and both readings hold the same `Calls`: what each
//! function takes and gives, and its body, or rows of what it gives at
//! points when it has none. `Exact` runs the body, or reads a row; with
//! neither, a call has no value (`Undefined::Unknown`). `Ranges` runs the
//! body, or else allows any value of the type, or none. Calls never go
//! round: `Calls::with` refuses a function that calls itself, however
//! far. A call takes the values of its arguments, as Rust's does: a
//! fault in one is the call's.
//!
//! A type parameter, `T` or `T: Number`, is a type a contract names but
//! does not fix. A contract is checked once with it; no value is of it.

use crate::expression::{check, eval, strict, Expression, Fault, Outcome, Reading, Standard};
use crate::graph::components;
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{Signed, Zero};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A ratio of two integers, in lowest terms, its lower part above zero.
/// Made only by `new`, `integer` and the operations, so there is no
/// other kind.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Rational(BigRational);

impl Rational {
    /// `numer / denom`. `None` when `denom` is zero.
    pub fn new(numer: impl Into<BigInt>, denom: impl Into<BigInt>) -> Option<Rational> {
        let denom = denom.into();
        match denom.is_zero() {
            true => None,
            false => Some(Rational(BigRational::new(numer.into(), denom))),
        }
    }
    pub fn integer(n: impl Into<BigInt>) -> Rational {
        Rational(BigRational::from_integer(n.into()))
    }
    pub fn numer(&self) -> &BigInt {
        self.0.numer()
    }
    pub fn denom(&self) -> &BigInt {
        self.0.denom()
    }
    pub fn is_integer(&self) -> bool {
        self.0.is_integer()
    }
    pub fn plus(&self, other: &Rational) -> Rational {
        Rational(&self.0 + &other.0)
    }
    pub fn minus(&self, other: &Rational) -> Rational {
        Rational(&self.0 - &other.0)
    }
    pub fn times(&self, other: &Rational) -> Rational {
        Rational(&self.0 * &other.0)
    }
    /// `None` when `other` is zero.
    pub fn over(&self, other: &Rational) -> Option<Rational> {
        match other.0.is_zero() {
            true => None,
            false => Some(Rational(&self.0 / &other.0)),
        }
    }
    /// The greatest whole number at most this one.
    fn floor(&self) -> Rational {
        Rational(self.0.floor())
    }
    /// The least whole number at least this one.
    fn ceil(&self) -> Rational {
        Rational(self.0.ceil())
    }
    /// The whole number nearest zero of those between zero and this one:
    /// Rust's rounding of `/` on integers.
    fn toward_zero(&self) -> Rational {
        Rational(self.0.trunc())
    }
    /// This one, when whole.
    fn to_integer(&self) -> Option<BigInt> {
        self.is_integer().then(|| self.0.to_integer())
    }
    pub fn abs(&self) -> Rational {
        Rational(self.0.abs())
    }
    pub fn is_zero(&self) -> bool {
        self.0.is_zero()
    }
}

/// A list that copies share: a clone counts one more holder, it copies
/// nothing. The fields of a record and the variants of an enum are one,
/// since every record or enum value carries its type, and a value is
/// cloned often: copied, the whole type tree was copied with it, about
/// 70% of `mc`'s time (thread "Check the symbolic run budget and speed",
/// 2026-12-05). Read as a `Vec`; changed in place, it is copied first if
/// another holds it.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Shared<T>(std::sync::Arc<Vec<T>>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(self.0.clone())
    }
}

impl<T> std::ops::Deref for Shared<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Vec<T> {
        &self.0
    }
}

impl<T: Clone> std::ops::DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        std::sync::Arc::make_mut(&mut self.0)
    }
}

impl<T> From<Vec<T>> for Shared<T> {
    fn from(v: Vec<T>) -> Self {
        Shared(std::sync::Arc::new(v))
    }
}

impl<T> FromIterator<T> for Shared<T> {
    fn from_iter<I: IntoIterator<Item = T>>(i: I) -> Self {
        Shared(std::sync::Arc::new(i.into_iter().collect()))
    }
}

impl<'a, T> IntoIterator for &'a Shared<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<T: Clone> IntoIterator for Shared<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        std::sync::Arc::unwrap_or_clone(self.0).into_iter()
    }
}

/// A record: its name and its fields, each a name and a type. Known by
/// all of it: two records of one name and other fields are two types.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Record {
    pub name: String,
    /// The types its parameters are given, `Pair<Int, Real>`: already
    /// written in its fields. Empty for a record with none.
    pub args: Vec<Type>,
    pub fields: Shared<(String, Type)>,
}

/// An enum, Rust's: a value that is one of its variants, each with the
/// values it holds, `enum Option<T> { None, Some(T) }`. Known by its
/// name and the types its parameters are given: `Option<Int>` and
/// `Option<Real>` are two types. One that holds itself (a tree) is cut
/// where it holds itself: there it has no variant written, and is the
/// same type, by name (trees, the user's go 12:33).
#[derive(Clone, Debug)]
pub struct Enum {
    pub name: String,
    /// The types its parameters are given, already written in its
    /// variants.
    pub args: Vec<Type>,
    /// Each variant: its name and the types of what it holds, in order.
    pub variants: Shared<(String, Vec<Type>)>,
    /// The names of what each variant holds, when it names them, Rust's
    /// `Move { x: integer, y: integer }`: in the order of its types.
    /// None for a variant that holds its values in order, `Some(T)`, nor
    /// past the end. Only how a value is written and read: a run holds
    /// them in order all the same.
    pub fields: Shared<Vec<String>>,
}

// Known by its name and arguments, and whether it is the stand-in of a
// type parameter: a parameter `Op` and a model's enum `Op` are two
// types (finding 46 E28).
impl PartialEq for Enum {
    fn eq(&self, other: &Enum) -> bool {
        self.name == other.name && self.args == other.args && self.stands_in() == other.stands_in()
    }
}

impl Eq for Enum {}

impl PartialOrd for Enum {
    fn partial_cmp(&self, other: &Enum) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Enum {
    fn cmp(&self, other: &Enum) -> std::cmp::Ordering {
        (&self.name, &self.args, self.stands_in()).cmp(&(&other.name, &other.args, other.stands_in()))
    }
}

impl std::hash::Hash for Enum {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.name.hash(h);
        self.args.hash(h);
        self.stands_in().hash(h);
    }
}

impl Enum {
    /// The stand-in of a type parameter (`generic::stand_in`): its
    /// variants are the parameter's name with `₁`, `₂`, `₃`.
    pub fn stands_in(&self) -> bool {
        self.variants.len() == crate::generic::STAND_INS
            && self.variants.iter().all(|(n, holds)| holds.is_empty() && n.ends_with(['₁', '₂', '₃']))
    }

    /// Cut where it holds itself: no variant written here; read it from
    /// the enum of that name around it.
    pub fn cut(&self) -> bool {
        self.variants.is_empty()
    }

    /// The place of the variant named `name`.
    pub fn variant(&self, name: &str) -> Option<usize> {
        self.variants.iter().position(|(n, _)| n == name)
    }

    /// The names of what variant `i` holds, `Move { x, y }`: None when it
    /// holds its values in order.
    pub fn fields_of(&self, i: usize) -> Option<&[String]> {
        self.fields.get(i).filter(|f| !f.is_empty()).map(Vec::as_slice)
    }
}

/// The type of a tuple `(a, b, …)`: a record with no name, its fields
/// named `0`, `1`, … in order, so that `t.0` reads the first. No
/// declared record has no name.
pub fn tuple(of: Vec<Type>) -> Type {
    let fields = of.into_iter().enumerate();
    let fields = fields.map(|(i, t)| (i.to_string(), t)).collect();
    Type::Record(Record {
        name: String::new(),
        args: vec![],
        fields,
    })
}

impl Record {
    /// The place and type of the first field named `name`.
    pub fn field(&self, name: &str) -> Option<(usize, &Type)> {
        let place = self.fields.iter().position(|(n, _)| n == name);
        // `.1` of a labelled tuple: by place.
        let place = match place {
            Some(p) => p,
            None if self.name.is_empty() => name.parse().ok().filter(|p| *p < self.fields.len())?,
            None => return None,
        };
        Some((place, &self.fields[place].1))
    }
    /// A tuple whose values have labels, `(sum: integer, n: integer)`.
    pub fn labelled(&self) -> bool {
        self.name.is_empty()
            && !self.fields.is_empty()
            && self.fields.iter().all(|(n, _)| n.parse::<usize>().is_err())
    }

    /// A declared record that holds its values in order, Rust's tuple
    /// struct, `record Id(integer)`: its fields are `0`, `1`, … as a
    /// tuple's, read `id.0`.
    pub fn positional(&self) -> bool {
        !self.name.is_empty() && positional(self.fields.iter().map(|(n, _)| n.as_str()))
    }
}

/// Field names `0`, `1`, … in order, at least one: a record that holds
/// its values in order.
pub fn positional<'a>(mut names: impl Iterator<Item = &'a str>) -> bool {
    let mut k = 0;
    for n in names.by_ref() {
        if n != k.to_string() {
            return false;
        }
        k += 1;
    }
    k > 0
}

/// What a loop carries, as the names its block binds: each value of a
/// labelled tuple, else the one value.
pub fn carried(start: &Type) -> Vec<Type> {
    match start {
        Type::Record(r) if r.labelled() => r.fields.iter().map(|(_, t)| t.clone()).collect(),
        t => vec![t.clone()],
    }
}

/// The next values a loop's block gives fit what it carries: the same
/// type, or the values of a labelled tuple, by place, in a plain one.
pub fn next_fits(start: &Type, next: &Type) -> bool {
    match (start, next) {
        (Type::Record(r), Type::Record(n)) if r.labelled() && n.name.is_empty() => {
            r.fields.len() == n.fields.len()
                && r.fields
                    .iter()
                    .zip(&n.fields)
                    .all(|((_, a), (_, b))| a == b)
        }
        _ => start == next,
    }
}

/// What a value of the simulation can be. A record is not a name: a
/// record named "rational" is not `rational`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Type {
    Truth,
    Int,
    Real,
    Record(Record),
    Enum(Enum),
    /// A sequence of values of one type, `[T]`: Rust's slice form. Its
    /// length is its own; it is not changed, only read (finding 3, step 2).
    Seq(Box<Type>),
    /// An encoded sequence, `[~T]`: its storage is bytes, which decode
    /// to values of `T`. Text is `[~char]` (UTF-8). Its length counts
    /// bytes, a place is a `byte`; `.decoded()` gives the `[T]`
    /// (finding 3, step 3; your "go", 2026-11-24).
    Encoded(Box<Type>),
    /// One grapheme, what a reader sees as one letter: opaque, with `==`
    /// and `<` in the order of its bytes. Written `'a'`; `'é'` written
    /// as e and an accent mark is one, and differs from the one-letter
    /// `'é'` (no normalising).
    Char,
    /// One byte of an encoded sequence: opaque, `==` only.
    Byte,
    /// A type a contract, a record or an enum names but does not fix, with its bound: `T`, or
    /// `T: Number`, a whole number or a real. No value is of it.
    Param {
        name: String,
        bound: Bound,
    },
    /// A machine integer, `i64`, `u8`: Rust's fixed-width integer, its
    /// values the whole numbers of its range. `+ - * / %` past the range
    /// have no value (`Undefined::Overflow`), as Rust's debug build
    /// panics (dry run, choice S1).
    Machine(Machine),
    /// A function, `fn(rational) -> rational`: what it takes and gives.
    /// Only an input is of it, called or passed on, never stored, given
    /// back or compared; `higher::instances` makes the function at each
    /// named function it is given.
    Fn(Vec<Type>, Box<Type>),
}

/// A machine integer type: signed or not, and its width in bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Machine {
    pub signed: bool,
    pub bits: u8,
}

impl Machine {
    /// `i8` to `i64`, `u8` to `u64`, as Rust names them.
    pub fn named(name: &str) -> Option<Machine> {
        let (signed, bits) = name.split_at(1);
        let signed = match signed {
            "i" => true,
            "u" => false,
            _ => return None,
        };
        let bits = match bits {
            "8" => 8,
            "16" => 16,
            "32" => 32,
            "64" => 64,
            _ => return None,
        };
        Some(Machine { signed, bits })
    }
    pub fn name(&self) -> String {
        format!("{}{}", if self.signed { "i" } else { "u" }, self.bits)
    }
    pub fn lowest(&self) -> BigInt {
        match self.signed {
            true => -(BigInt::from(1) << (self.bits - 1)),
            false => BigInt::from(0),
        }
    }
    pub fn highest(&self) -> BigInt {
        match self.signed {
            true => (BigInt::from(1) << (self.bits - 1)) - 1,
            false => (BigInt::from(1) << self.bits) - 1,
        }
    }
    pub fn holds(&self, n: &BigInt) -> bool {
        &self.lowest() <= n && n <= &self.highest()
    }
    /// Rust's lossless `From`: every value of `from` is one of `self`.
    pub fn widens(&self, from: Machine) -> bool {
        self.lowest() <= from.lowest() && from.highest() <= self.highest()
    }
    /// How many values it has, when few enough to try them all.
    pub fn size(&self) -> Option<usize> {
        (self.bits <= 16).then(|| 1usize << self.bits)
    }
}

/// What a type parameter promises: nothing but `==`, or a number, with
/// `+`, `-`, `*`, `<`, `<=` and `within`. Rust's `T` and `T: Number`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Bound {
    Any,
    Number,
}

impl Bound {
    /// `t` keeps the promise: any type, or `Int`, `Real` or a parameter
    /// bound by `Number`, for `Number`.
    pub fn admits(&self, t: &Type) -> bool {
        match self {
            Bound::Any => true,
            Bound::Number => number(t),
        }
    }
}

impl Type {
    /// `self` with each parameter `given` names replaced by its type, in
    /// records too. By name only: whether the type is one the bound
    /// admits (`Bound::admits`) is the caller's to ask.
    pub fn given(&self, given: &BTreeMap<String, Type>) -> Type {
        match self {
            Type::Param { name, .. } => given.get(name).cloned().unwrap_or_else(|| self.clone()),
            Type::Record(r) => Type::Record(Record {
                name: r.name.clone(),
                args: r.args.iter().map(|t| t.given(given)).collect(),
                fields: r
                    .fields
                    .iter()
                    .map(|(n, t)| (n.clone(), t.given(given)))
                    .collect(),
            }),
            Type::Enum(e) => Type::Enum(Enum {
                name: e.name.clone(),
                args: e.args.iter().map(|t| t.given(given)).collect(),
                variants: e
                    .variants
                    .iter()
                    .map(|(n, ts)| (n.clone(), ts.iter().map(|t| t.given(given)).collect()))
                    .collect(),
                fields: e.fields.clone(),
            }),
            Type::Seq(t) => Type::Seq(Box::new(t.given(given))),
            Type::Encoded(t) => Type::Encoded(Box::new(t.given(given))),
            Type::Fn(ts, g) => Type::Fn(ts.iter().map(|t| t.given(given)).collect(), Box::new(g.given(given))),
            _ => self.clone(),
        }
    }
    /// It names a type parameter, in a record too.
    pub fn open(&self) -> bool {
        match self {
            Type::Param { .. } => true,
            Type::Record(r) => r.fields.iter().any(|(_, t)| t.open()),
            Type::Enum(e) => e.variants.iter().any(|(_, ts)| ts.iter().any(Type::open)),
            Type::Seq(t) | Type::Encoded(t) => t.open(),
            Type::Fn(ts, g) => ts.iter().any(Type::open) || g.open(),
            _ => false,
        }
    }
    /// Learns what each parameter of `self` stands for, from `actual`,
    /// a type of the same shape: `Option<T>` against `Option<Int>`
    /// learns `T` is `Int`. False when the two differ elsewhere, or a
    /// parameter would stand for two types.
    /// `actual` is `self`, but where a hole not told yet stands in it.
    pub fn told_as(&self, actual: &Type) -> bool {
        match (self, actual) {
            (_, Type::Param { name, .. }) if name.starts_with('?') => true,
            // A record or an enum is told by its name and arguments,
            // whatever depth a tree in it is written to; a tuple by its
            // fields.
            (Type::Record(a), Type::Record(b)) => {
                a.name == b.name
                    && a.args.len() == b.args.len()
                    && a.args.iter().zip(&b.args).all(|(x, y)| x.told_as(y))
                    && (!a.name.is_empty()
                        || (a.fields.len() == b.fields.len()
                            && a.fields.iter().zip(&b.fields).all(|((n, x), (m, y))| n == m && x.told_as(y))))
            }
            (Type::Enum(a), Type::Enum(b)) => {
                a.name == b.name
                    && a.args.len() == b.args.len()
                    && a.args.iter().zip(&b.args).all(|(x, y)| x.told_as(y))
            }
            (Type::Seq(a), Type::Seq(b)) | (Type::Encoded(a), Type::Encoded(b)) => a.told_as(b),
            (Type::Fn(a, x), Type::Fn(b, y)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.told_as(q)) && x.told_as(y)
            }
            (a, b) => a == b,
        }
    }

    pub fn learn(&self, actual: &Type, learnt: &mut BTreeMap<String, Type>) -> bool {
        match (self, actual) {
            // A hole not told yet, `[]`'s, teaches nothing and fits:
            // where the value goes settles it.
            (_, Type::Param { name, .. }) if name.starts_with('?') => true,
            (Type::Param { name, .. }, t) => match learnt.get(name) {
                Some(known) => known == t,
                None => {
                    learnt.insert(name.clone(), t.clone());
                    true
                }
            },
            (Type::Record(a), Type::Record(b)) => {
                a.name == b.name
                    && a.fields.len() == b.fields.len()
                    && a.fields
                        .iter()
                        .zip(&b.fields)
                        .all(|((n, x), (m, y))| n == m && x.learn(y, learnt))
            }
            // By its arguments when both say them: an enum that holds
            // itself is written inside with no variant (`Tree<Op>`).
            (Type::Enum(a), Type::Enum(b))
                if a.name == b.name && !a.args.is_empty() && a.args.len() == b.args.len() =>
            {
                a.args.iter().zip(&b.args).all(|(x, y)| x.learn(y, learnt))
            }
            (Type::Enum(a), Type::Enum(b)) => {
                a.name == b.name
                    && a.variants.len() == b.variants.len()
                    && a.variants
                        .iter()
                        .zip(&b.variants)
                        .all(|((n, xs), (m, ys))| {
                            n == m
                                && xs.len() == ys.len()
                                && xs.iter().zip(ys).all(|(x, y)| x.learn(y, learnt))
                        })
            }
            (Type::Seq(a), Type::Seq(b)) | (Type::Encoded(a), Type::Encoded(b)) => {
                a.learn(b, learnt)
            }
            (Type::Fn(a, x), Type::Fn(b, y)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.learn(q, learnt)) && x.learn(y, learnt)
            }
            (a, b) => a == b,
        }
    }
}

/// The Unicode version of the grapheme decoder, `s.decoded()`: a project
/// that names another in `[text] unicode` is refused (P015).
pub const UNICODE: (u64, u64, u64) = unicode_segmentation::UNICODE_VERSION;

/// An exact value. Its order is only for keeping values in sets: it
/// is not the order of numbers between kinds.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Value {
    Truth(bool),
    Int(BigInt),
    Real(Rational),
    /// A record and the value of each field, in order.
    Record(Record, Vec<Value>),
    /// A record known in part, `Location { depth: 2, .. }`: each field's
    /// value, `None` where it is not known, at least one. Made by
    /// `Value::partial`. Reading a field not known has no value
    /// (`Undefined::Unknown`), nor has `==` that only it decides.
    Partial(Record, Vec<Option<Value>>),
    /// A variant of an enum, by its place, and what it holds.
    Variant(Enum, usize, Vec<Value>),
    /// A sequence: the type of what it holds, and each value in order.
    Seq(Type, Vec<Value>),
    /// Text, `[~char]`: its bytes, UTF-8.
    Text(String),
    /// A char: one grapheme, its bytes, UTF-8.
    Char(String),
    /// One byte of an encoded sequence.
    Byte(u8),
    /// A machine integer: its type, and its number, in the type's range.
    Fixed(Machine, BigInt),
    /// A value no row gives, in a symbolic run: what an opaque function
    /// gave, or a part of it, by its place in the run's `Choices`.
    /// Read only through the operations, which refine it, or split the
    /// run (dry run, choice S5).
    Unknown(u32),
    /// `_` in a row: any value of the type, not stated (the
    /// user's S8, the same `_` as a partial body's). A row with one is
    /// read as a claim over every value there, by bounds.
    Any(Type),
    /// A named function, by its path, in a row of a function that takes
    /// one: `(Prices::with_tax, 2.0) -> 2.88`.
    Fn(String),
    /// `#a` in a row or a row (distinct opaque values, the user's
    /// A to D, 2026-12-04): one value of its type known only by its
    /// name. The same name in one row is the same value, two names are
    /// two values; nothing else of it is known. Only of a type whose
    /// values are not all written: a record with `..`, an opaque record,
    /// a type parameter.
    Named(Type, String),
}

impl Value {
    /// A record of these fields: known in part when one is `None`.
    pub fn partial(r: Record, fields: Vec<Option<Value>>) -> Value {
        match fields.iter().all(Option::is_some) {
            true => Value::Record(r, fields.into_iter().flatten().collect()),
            false => Value::Partial(r, fields),
        }
    }
}

/// A call of `f` at `args`, each bound to a name of its own: a value
/// known in part has no expression that gives it.
pub fn call_at(f: &str, args: &[Value]) -> (Expression<Op>, BTreeMap<String, Value>) {
    let names: Vec<String> = (0..args.len()).map(|i| format!("#{i}")).collect();
    let call = Expression::Apply(
        Op::Call(f.to_string(), crate::simulation::Site::default()),
        names
            .iter()
            .map(|n| crate::expression::Arg {
                binds: vec![],
                body: Expression::Name(n.clone()),
            })
            .collect(),
    );
    (call, names.into_iter().zip(args.iter().cloned()).collect())
}

/// Whether `a` and `b` are one value: `Err` with the path of a field not
/// known, `R::f`, when only fields not known could tell; false when a
/// known field differs, whatever the others.
pub fn same(a: &Value, b: &Value) -> Result<bool, String> {
    alike(a, b, false)
}

/// `same`, of a value and what a row or a measurement says of it:
/// the fields a record with `..` does not state are not compared, since
/// the model says nothing of them (finding 19).
pub fn matches(got: &Value, said: &Value) -> Result<bool, String> {
    alike(got, said, true)
}

fn alike(a: &Value, b: &Value, rest_free: bool) -> Result<bool, String> {
    let same = |x: &Value, y: &Value| alike(x, y, rest_free);
    // `_` in what a row says: any value does (the user's S8).
    match (a, b) {
        (_, Value::Any(_)) if rest_free => return Ok(true),
        (Value::Any(_), _) | (_, Value::Any(_)) => return Err("_".to_string()),
        _ => {}
    }
    // `#a`: the same name is the same value, two names two values; a
    // value written otherwise may be either.
    match (a, b) {
        (Value::Named(_, x), Value::Named(_, y)) => return Ok(x == y),
        (Value::Named(_, x), _) | (_, Value::Named(_, x)) => return Err(format!("#{x}")),
        _ => {}
    }
    let fields = |v: &Value| -> Option<(Record, Vec<Option<Value>>)> {
        match v {
            Value::Record(r, vs) => Some((r.clone(), vs.iter().cloned().map(Some).collect())),
            Value::Partial(r, vs) => Some((r.clone(), vs.clone())),
            _ => None,
        }
    };
    let held = match (a, b) {
        (Value::Variant(e, i, xs), Value::Variant(f, j, ys)) => {
            // Of one enum, written to any depth where it holds itself.
            let one = e == f || (e.name == f.name && e.args == f.args);
            Some((one && i == j && xs.len() == ys.len(), xs, ys))
        }
        (Value::Seq(t, xs), Value::Seq(u, ys)) => {
            Some((same_but_cut(t, u) && xs.len() == ys.len(), xs, ys))
        }
        _ => None,
    };
    if let Some((alike, xs, ys)) = held {
        if !alike {
            return Ok(false);
        }
        let mut unknown = None;
        for (x, y) in xs.iter().zip(ys) {
            match same(x, y) {
                Ok(true) => {}
                Ok(false) => return Ok(false),
                Err(g) => _ = unknown.get_or_insert(g),
            }
        }
        return match unknown {
            Some(g) => Err(g),
            None => Ok(true),
        };
    }
    let (Some((r, xs)), Some((t, ys))) = (fields(a), fields(b)) else {
        return Ok(a == b);
    };
    if (r != t && (r.name != t.name || r.args != t.args)) || xs.len() != ys.len() {
        return Ok(false);
    }
    let r = if r.fields.len() == xs.len() { r } else { t };
    let mut unknown = None;
    for (i, (x, y)) in xs.iter().zip(&ys).enumerate() {
        let field = || format!("{}::{}", r.name, r.fields[i].0);
        if rest_free && r.fields[i].0 == crate::model::REST {
            continue;
        }
        match (x, y) {
            (Some(x), Some(y)) => match same(x, y) {
                Ok(true) => {}
                Ok(false) => return Ok(false),
                Err(g) => _ = unknown.get_or_insert(g),
            },
            _ => _ = unknown.get_or_insert_with(field),
        }
    }
    match unknown {
        Some(g) => Err(g),
        None => Ok(true),
    }
}

/// Why an operation has no value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Undefined {
    DivisionByZero,
    /// A call of this function has no value here: it has no body, and no
    /// row gives one at these arguments.
    Unknown(String),
    /// A budget was reached before the value was: what it was, and where.
    Budget(String),
    /// A value outside the range of its type, at a call: what, and where.
    Outside(String),
    /// `xs[i]` with no value at `i`: below zero, or at or past its length.
    Index(String),
    /// An `until` whose carried values came back to ones it had already
    /// carried, every one known: it can never end (finding 39 G). The
    /// function whose body holds it, once known, the values, and the
    /// turns between the two times.
    EndlessRepeat {
        inside: Option<String>,
        state: String,
        turns: usize,
    },
    /// A machine integer past its type's range: what, and the type.
    Overflow(String),
    /// Two givens with `_` match a call and give two values: which is
    /// meant is not said. The call, and the two values.
    Ambiguous(String),
    /// A symbolic run read an unknown value whose cases differ: the run
    /// stops here, and is run again once for each case (`symbolic`).
    Split(u32),
}

impl Undefined {
    /// What an endless loop says: where it is, the state that came back.
    /// `here`, the function read, when no body it calls holds the loop.
    pub fn endless(&self, here: Option<&str>) -> Option<String> {
        let Undefined::EndlessRepeat {
            inside,
            state,
            turns,
        } = self
        else {
            return None;
        };
        let place = match inside.as_deref().or(here) {
            Some(f) => format!("the `until` in `{f}`"),
            None => "an `until`".to_string(),
        };
        let turns = match turns {
            1 => "1 turn".to_string(),
            n => format!("{n} turns"),
        };
        Some(format!(
            "{place} never ends: what it carries, {state}, came back after {turns}"
        ))
    }
}

/// An endless `until` met in the body of `f`, said to be there, when
/// no deeper body held it.
fn held_in(f: &str, gives: Exactly) -> Exactly {
    match gives {
        Err(Fault::Op(Undefined::EndlessRepeat {
            inside: None,
            state,
            turns,
        })) => Err(Fault::Op(Undefined::EndlessRepeat {
            inside: Some(f.to_string()),
            state,
            turns,
        })),
        gives => gives,
    }
}

/// Whether `v` is known all through: no record known only in part.
pub fn known(v: &Value) -> bool {
    match v {
        Value::Partial(..) | Value::Unknown(_) | Value::Any(_) => false,
        Value::Record(_, vs) | Value::Variant(_, _, vs) | Value::Seq(_, vs) => vs.iter().all(known),
        _ => true,
    }
}

/// Whole numbers from `low` to `high`, both in: the type `0..=9`, an
/// `Int` that is checked (finding 11). Rust writes the same range of
/// numbers `0..=9`; as a type it is Ada's `range 0 .. 9`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Range {
    pub low: BigInt,
    pub high: BigInt,
}

impl Range {
    /// `value` is a whole number in the range.
    pub fn holds(&self, value: &Value) -> bool {
        matches!(value, Value::Int(n) if &self.low <= n && n <= &self.high)
    }
    /// The bounds of its numbers; `None` when it has none.
    pub fn bounds(&self) -> Option<Bounds> {
        Bounds::between(
            Numbers::Int,
            Rational::integer(self.low.clone()),
            Rational::integer(self.high.clone()),
        )
    }
    /// `b` cut to the range: `None` when no number of `b` is in it; and
    /// whether some of `b` is outside it.
    fn cut(&self, b: &Bounds) -> Option<(Bounds, bool)> {
        let Span::Number(Numbers::Int, low, high) = &b.span else {
            return Some((b.clone(), true));
        };
        let (rl, rh) = (
            Rational::integer(self.low.clone()),
            Rational::integer(self.high.clone()),
        );
        let outside = End::low(low) < End::At(rl.clone()) || End::At(rh.clone()) < End::high(high);
        let low = low.clone().map_or(rl.clone(), |l| l.max(rl));
        let high = high.clone().map_or(rh.clone(), |h| h.min(rh));
        (low <= high).then(|| {
            let span = Span::Number(Numbers::Int, Some(low), Some(high));
            (
                Bounds {
                    span,
                    may_fault: b.may_fault,
                },
                outside,
            )
        })
    }
}

impl std::fmt::Display for Range {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}..={}", self.low, self.high)
    }
}

/// How far one computation through calls may go, each a setting: the
/// most calls from outside one call, and the most levels of the bodies
/// active at once. A reading that reaches one gives `Undefined::Budget`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub steps: usize,
    pub depth: usize,
}

/// A million calls; 1,000 levels, what `expression` says a thread of
/// 2 MiB holds in a debug build.
impl Default for Budget {
    fn default() -> Budget {
        Budget {
            steps: 100_000,
            depth: 1_000,
        }
    }
}

/// What whole-number arithmetic does where Rust's languages differ: the
/// model's setting, `[model]` in `mitra.toml` (the user's ask S1, S2,
/// 2026-11-28). The default is Rust's: a machine integer past its range
/// is no value (a debug build panics), and `/` rounds toward zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Arithmetic {
    pub overflow: Overflow,
    pub division: Division,
}

/// A machine integer's result past its type's range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overflow {
    /// No value: `Undefined::Overflow` (Rust's debug build, `checked_*`,
    /// Swift, Ada).
    #[default]
    Fail,
    /// Taken around the range, modulo 2^bits (Rust's release build,
    /// `wrapping_*`, C's unsigned, Java, Go).
    Wrap,
    /// The nearest end of the range (`saturating_*`, DSP code, Zig `+|`).
    Clamp,
}

/// Where `/` on whole numbers rounds, and so the sign `%` takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Division {
    /// Toward zero; `%` takes the sign of `a` (Rust, C, Java, Go, Swift).
    #[default]
    TowardZero,
    /// Down; `%` takes the sign of `b` (Python, Ruby, Haskell's `div`).
    Floor,
}

impl Arithmetic {
    /// `a / b` and `a % b`, with `b` not zero.
    pub fn divide(&self, a: &BigInt, b: &BigInt) -> (BigInt, BigInt) {
        let (q, r) = (a / b, a % b);
        match self.division {
            Division::Floor if !r.is_zero() && (r.is_negative() != b.is_negative()) => (q - 1, r + b),
            _ => (q, r),
        }
    }
    /// `n` in `m`'s range, as the setting says: `None` when it fails.
    pub fn kept(&self, m: &Machine, n: BigInt) -> Option<BigInt> {
        if m.holds(&n) {
            return Some(n);
        }
        match self.overflow {
            Overflow::Fail => None,
            Overflow::Clamp => Some(n.clamp(m.lowest(), m.highest())),
            Overflow::Wrap => {
                let size = BigInt::from(1) << m.bits;
                let lo = m.lowest();
                let off = ((n - &lo) % &size + &size) % &size;
                Some(lo + off)
            }
        }
    }
}

/// The calls of one function `Ranges` has read: arguments, and outcome.
type Seen = Vec<(Vec<Bounds>, Bounded)>;

/// What the readings remember of calls: a call's outcome at its
/// arguments, each body's height, and the count of steps and levels of
/// the computation under way. It never changes an answer, so two are
/// always equal, and a copy starts empty.
#[derive(Default)]
struct Memo {
    exact: std::sync::Mutex<BTreeMap<(String, Vec<Value>), Exactly>>,
    ranges: std::sync::Mutex<BTreeMap<String, Seen>>,
    heights: std::sync::Mutex<BTreeMap<String, usize>>,
    depth: std::sync::atomic::AtomicUsize,
    steps: std::sync::atomic::AtomicUsize,
    /// The promises `Ranges` read since `Calls::read` last took them.
    read: std::sync::Mutex<BTreeSet<String>>,
    /// The functions whose promises `Ranges` is reading now: a call of
    /// one of them inside its own promise is only its type.
    promising: std::sync::Mutex<BTreeSet<String>>,
    /// The calls `Ranges` is reading now, by function and bounds: one
    /// of them again inside itself (a tree's part read as any tree)
    /// gives any value, which may fault, not a computation that only a
    /// budget ends.
    reading: std::sync::Mutex<Vec<(String, Vec<Bounds>)>>,
}

impl Clone for Memo {
    fn clone(&self) -> Memo {
        Memo::default()
    }
}

impl PartialEq for Memo {
    fn eq(&self, _: &Memo) -> bool {
        true
    }
}

impl Eq for Memo {}

impl std::fmt::Debug for Memo {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Memo")
    }
}

fn plain_arg(body: Expression<Op>) -> crate::expression::Arg<Op> {
    crate::expression::Arg {
        binds: vec![],
        body,
    }
}

/// The levels of `e`.
fn height<Op>(e: &Expression<Op>) -> usize {
    match e {
        Expression::Name(_) => 1,
        Expression::Apply(_, args) => 1 + args.iter().map(|a| height(&a.body)).max().unwrap_or(0),
    }
}

/// One call under way: its levels counted until it ends.
struct Active<'m> {
    memo: &'m Memo,
    levels: usize,
}

impl Drop for Active<'_> {
    fn drop(&mut self) {
        self.memo
            .depth
            .fetch_sub(self.levels, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Where a call is written: its line and column in the file of the body
/// it is in, from 1; 0 when it is not written (a call Mitra makes). Never
/// compared: one call written twice is the same call.
#[derive(Clone, Copy, Debug, Default)]
pub struct Site {
    pub line: u32,
    pub column: u32,
}
impl PartialEq for Site {
    fn eq(&self, _: &Site) -> bool {
        true
    }
}
impl Eq for Site {}
impl PartialOrd for Site {
    fn partial_cmp(&self, other: &Site) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Site {
    fn cmp(&self, _: &Site) -> std::cmp::Ordering {
        std::cmp::Ordering::Equal
    }
}

/// The operations, in Rust's form.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Op {
    /// Constants: `true`, `3`, `1/3`.
    Truth(bool),
    Int(BigInt),
    Real(Rational),
    /// `!a`, `a && b`, `a || b`: `&&` and `||` drop what `b` gives,
    /// fault included, when `a` decides. `Exact` does not compute `b`
    /// then; `Ranges` computes both.
    Not,
    And,
    Or,
    /// `a + b`, `a - b`, `a * b` on two `Int` or two `Real`.
    Add,
    Sub,
    Mul,
    /// `a / b` on two `Int`, rounded toward zero as Rust does (`-7 / 2`
    /// is -3), or on two `Real`, exactly. No value when `b` is zero.
    Div,
    /// `a % b` on two `Int`: what `a / b` leaves, of the sign of `a`, as
    /// Rust does (`-7 % 2` is -1). No value when `b` is zero.
    Rem,
    /// `a < b`, `a <= b` on two `Int` or two `Real`.
    Less,
    AtMost,
    /// `a == b` on two values of one type.
    Equal,
    /// `within(a, b, tol)`: `|a - b| <= tol`, on three `Int` or three
    /// `Real`. Rust would write `(a - b).abs() <= tol`.
    Within,
    /// `if c { a } else { b }`: gives what the branch `c` takes gives,
    /// and drops the other, fault included. `Exact` computes only the
    /// branch taken; `Ranges` both.
    If,
    /// `R { x: a, y: b }`, the fields in the record's order.
    Make(Record),
    /// `r.x`: the first field named `x`.
    Field(String),
    /// `let x = a; b`: `b`, with `x` standing for what `a` gives. The
    /// second argument binds `x`.
    Let,
    /// `(lo..hi).all(|x| p)`: `p` holds for every whole number `x` from
    /// `lo` up to `hi`, `hi` left out. The third argument binds `x`, an
    /// `Int`, and is read for each number in turn, as `&&` reads.
    All,
    /// `sun::light(a, b)`: the function at this path, at these arguments,
    /// and where the call is written (the user's T1).
    Call(String, Site),
    /// `first::<integer>(xs)`, or `first(xs)` to a function with type
    /// parameters: the function at this path, each of its parameters
    /// given a type. Only while the model is read: once read, each is a
    /// `Call` of the function made at those types (`generic::instances`).
    Generic(String, Vec<(String, Type)>, Site),
    /// A named function given where a function is taken, `twice(with_tax,
    /// p)`: its path and its type. Only until `higher::instances`.
    FnRef(String, Type),
    /// A call of an input that is a function, `f(x)`: its name and type.
    /// Only until `higher::instances`.
    CallInput(String, Type),
    /// `_` in a body, a partial body (the user's topic 2): some value of
    /// its type, not said which. Only until `model::settle_holes` makes
    /// it a call of an opaque function of the inputs.
    Hole(Type),
    /// `all x: T, y: U { p }` in a claim (the user's quantifier, A to G):
    /// `p` for every value of each type, its one argument binding a name
    /// for each.
    Every(Vec<Type>),
    /// `Some(a)`: the variant at this place of the enum, holding what its
    /// arguments give.
    Variant(Enum, usize),
    /// `match e { None => a, Some(x) => b }`: what the arm of the variant
    /// `e` gives gives, the others dropped. The first argument is `e`;
    /// then one arm per variant, in the enum's order, each binding what
    /// its variant holds. Rust's `match`, every variant covered.
    Match(Enum),
    /// `[a, b, c]`: a sequence of what its arguments give, each of this
    /// type; `[]` holds none.
    Seq(Type),
    /// `xs.len()`: how many values a sequence holds, an `Int`.
    Len,
    /// `xs[i]`: the value at place `i` of a sequence, from 0. No value
    /// below 0, or at its length or past it, as Rust's `xs[i]` panics.
    /// Of text, the byte at place `i`.
    Index,
    /// `"abc"`: text, encoded.
    Text(String),
    /// `'a'`: a char, one grapheme.
    Char(String),
    /// `a ++ b`: the values of `a`, then those of `b`; of text, its bytes.
    Join,
    /// `a.starts_with(b)`: the first values of `a` are those of `b`; of
    /// text, its first bytes.
    StartsWith,
    /// `a.ends_with(b)`: the last values of `a` are those of `b`; of
    /// text, its last bytes (gap 36, 2026-12-19).
    EndsWith,
    /// `a.contains(b)`: the text `b` is in the text `a`, byte by byte;
    /// `""` is in every text (gap 36).
    Contains,
    /// `xs.decoded()`: the sequence an encoded one decodes to; a plain
    /// one is its own. Text decodes to its graphemes.
    Decoded,
    /// `xs.fold((sum: 0, n: 0)) { x -> (sum + x, n + 1) }`: the values
    /// carried, from the second argument, through each value of the
    /// sequence `xs` in turn. The third argument binds the value, then
    /// each label of the carried tuple (or the one value carried), and
    /// gives the next values, by place. Gives the last carried.
    Fold,
    /// `until((h: s, got: g), done) { (h2, g2) }`: from the first
    /// argument, the next values while `done` does not hold. The second
    /// and third arguments bind the labels. Gives the first carried
    /// where `done` holds; each turn is a step of the budget.
    Until,
    /// `5` where an `i64` is wanted: a machine integer constant, its type
    /// settled from where it is written (dry run, choice P2).
    Fixed(Machine, BigInt),
    /// `integer::from(x)` (`None`), `i64::from(x)`: a machine integer as
    /// a type that holds every value of it, as Rust's `From`.
    Widen(Option<Machine>),
    /// `u8::narrow(x)`: an `integer` as this machine type, no value past
    /// its range, as a division by zero (dry run, the user's S3; a
    /// primitive: `u8::try_from` in std gives a `Result` above it).
    Narrow(Machine),
    /// `x as i64`, `x as integer`: an integer of any integer type as
    /// this one (`None` for `integer`), no value past its range: never a
    /// wrap (the user's go, 2026-12-19). A widening always has one.
    As(Option<Machine>),
    /// `calls(Tool::call)`: the calls the run made to this function, in
    /// the order they began, each a labelled tuple `(at: integer, …what
    /// it takes, what it gives)`, `at` its place among all the run's
    /// calls (dry run, choices S2, S3).
    Calls(String),
    /// A route short form, `never Tool::call(_)`, `at most 2 f(_)`,
    /// `g(x) only after f(x) -> true`: a truth over the run's calls.
    Route(Box<Route>),
    /// The run a claim's route forms read: gives what its argument gives,
    /// and from then on the calls of the run read are those made so far.
    Traced,
}

/// A route short form (dry run, choice P4): how it counts, the calls it
/// counts, and for `only after`, the calls that must come first.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Route {
    pub kind: RouteKind,
    pub call: CallPattern,
    pub after: Option<CallPattern>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RouteKind {
    /// `never`, `once`, `exactly n`, `at least n`, `at most n`: the
    /// count of the calls that match, against the first argument.
    Count(Compare),
    /// `always f(x) -> y: p`: `p` holds at each call that matches; the
    /// last argument binds the route's names.
    Always,
    /// `g(x) only after f(x) -> v`: each call that matches `call` has one
    /// that matches `after` before it, with the same values where the
    /// two name the same.
    After,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Compare {
    Exactly,
    AtLeast,
    AtMost,
}

/// `Tool::call(t, _) -> Ok(_)`: a function by its path, a pattern for
/// each input, and perhaps one for what it gave.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CallPattern {
    pub f: String,
    pub args: Vec<Pat>,
    pub gives: Option<Pat>,
}

/// A pattern, of an arm of a `match` or in a route: `_` any value; a new
/// name, which binds the value; in a route, the value of the route's
/// argument at this place; a variant, by its place in its enum, or a
/// tuple or record, with a pattern for each thing it holds, in order.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pat {
    Any,
    Bind(String),
    Is(usize),
    Variant(Enum, usize, Vec<Pat>),
    Fields(Record, Vec<Pat>),
}

impl Pat {
    /// The names it binds, in order, one twice when written twice.
    pub fn names(&self) -> Vec<&String> {
        match self {
            Pat::Any | Pat::Is(_) => vec![],
            Pat::Bind(n) => vec![n],
            Pat::Variant(_, _, ps) | Pat::Fields(_, ps) => ps.iter().flat_map(Pat::names).collect(),
        }
    }
    /// Whether it matches whatever it reads.
    pub fn always(&self) -> bool {
        match self {
            Pat::Any | Pat::Bind(_) => true,
            Pat::Is(_) | Pat::Variant(..) => false,
            Pat::Fields(_, ps) => ps.iter().all(Pat::always),
        }
    }
    /// Each `_`, name and value in it, with the type of what it reads:
    /// `of`, for the whole.
    pub fn places<'p>(&'p self, of: &Type) -> Vec<(&'p Pat, Type)> {
        let inside = |ps: &'p [Pat], ts: Vec<Type>| ps.iter().zip(ts).flat_map(|(p, t)| p.places(&t)).collect();
        match (self, of) {
            // A tree's inner one is written with no variant: the
            // pattern's own enum says what it holds.
            (Pat::Variant(own, i, ps), Type::Enum(e)) => {
                let held = e.variants.get(*i).or_else(|| own.variants.get(*i)).map(|(_, ts)| ts.clone()).unwrap_or_default();
                inside(ps, held)
            }
            (Pat::Variant(e, i, ps), _) => inside(ps, e.variants.get(*i).map(|(_, ts)| ts.clone()).unwrap_or_default()),
            (Pat::Fields(_, ps), Type::Record(r)) | (Pat::Fields(r, ps), _) => inside(ps, r.fields.iter().map(|(_, t)| t.clone()).collect()),
            _ => vec![(self, of.clone())],
        }
    }
    /// It, the place of each value moved by `offset`.
    pub fn moved(self, offset: usize) -> Pat {
        let all = |ps: Vec<Pat>| ps.into_iter().map(|p| p.moved(offset)).collect();
        match self {
            Pat::Is(k) => Pat::Is(k + offset),
            Pat::Variant(e, i, ps) => Pat::Variant(e, i, all(ps)),
            Pat::Fields(r, ps) => Pat::Fields(r, all(ps)),
            p => p,
        }
    }
    /// The places of the values it compares with.
    fn values(&self) -> Vec<usize> {
        match self {
            Pat::Any | Pat::Bind(_) => vec![],
            Pat::Is(k) => vec![*k],
            Pat::Variant(_, _, ps) | Pat::Fields(_, ps) => ps.iter().flat_map(Pat::values).collect(),
        }
    }
}

impl CallPattern {
    /// Each `_`, name and value in its patterns, with the type of what it
    /// reads in a call of a function that takes and gives these.
    pub fn places(&self, takes: &[(String, Type)], gives: &Type) -> Vec<(&Pat, Type)> {
        let takes = self.args.iter().zip(takes.iter().map(|(_, t)| t));
        takes.chain(self.gives.iter().map(|g| (g, gives))).flat_map(|(p, t)| p.places(t)).collect()
    }
    /// The names its patterns bind, one twice when written twice.
    pub fn names(&self) -> Vec<&String> {
        self.args.iter().chain(self.gives.iter()).flat_map(Pat::names).collect()
    }
}

impl Route {
    /// The names its patterns bind, in order, each once.
    pub fn binders(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for p in std::iter::once(&self.call).chain(self.after.iter()) {
            for n in p.names() {
                if !names.contains(n) {
                    names.push(n.clone());
                }
            }
        }
        names
    }
    /// How many arguments it takes: the count, the values its patterns
    /// compare with, and the condition of `always`.
    pub fn arity(&self) -> usize {
        let counted = matches!(self.kind, RouteKind::Count(_)) as usize;
        let always = matches!(self.kind, RouteKind::Always) as usize;
        counted + self.values().len() + always
    }
    /// The places of the arguments its patterns compare with.
    pub fn values(&self) -> Vec<usize> {
        let mut at = Vec::new();
        for p in std::iter::once(&self.call).chain(self.after.iter()) {
            for pat in p.args.iter().chain(p.gives.iter()) {
                at.extend(pat.values());
            }
        }
        at
    }
    /// The functions it names.
    pub fn names(&self) -> Vec<&str> {
        std::iter::once(&self.call).chain(self.after.iter()).map(|p| p.f.as_str()).collect()
    }
    /// The type of each name it binds, from the functions it names.
    pub fn binder_types(&self, calls: &Calls) -> Option<Vec<Type>> {
        let mut types: BTreeMap<String, Type> = BTreeMap::new();
        for p in std::iter::once(&self.call).chain(self.after.iter()) {
            let callee = calls.get(&p.f)?;
            for (pat, t) in p.places(&callee.takes, &callee.gives) {
                if let Pat::Bind(n) = pat {
                    if types.get(n).is_some_and(|u| *u != t) {
                        return None;
                    }
                    types.insert(n.clone(), t);
                }
            }
        }
        self.binders().iter().map(|n| types.get(n).cloned()).collect()
    }
}

/// The type of what `calls(f)` gives: a sequence of records
/// `(at: integer, ended: integer, takes: (…its inputs by name), gives: T)`
/// (the user's S5, S6, 2026-11-28). `at` is its place among the calls
/// the run began, `ended` how many it had begun when this one ended: the
/// calls it made are those whose `at` is past its own and below `ended`.
/// `takes` and `gives` are words of the record, so no input's name can
/// be one of them. `None` when two inputs share a name.
pub fn calls_type(callee: &Callee) -> Option<Type> {
    let mut seen = BTreeSet::new();
    if !callee.takes.iter().all(|(n, _)| seen.insert(n.clone())) {
        return None;
    }
    let takes = Type::Record(Record { name: String::new(), args: vec![], fields: callee.takes.clone().into() });
    let fields = vec![
        ("at".to_string(), Type::Int),
        ("ended".to_string(), Type::Int),
        ("takes".to_string(), takes),
        ("gives".to_string(), callee.gives.clone()),
    ];
    Some(Type::Seq(Box::new(Type::Record(Record {
        name: String::new(),
        args: vec![],
        fields: fields.into(),
    }))))
}

/// A function a call can name: what it takes, each by name, what it
/// gives, and its body; or, with no body, rows of what it gives at
/// points (its facts, observations). With neither it is opaque.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Callee {
    /// With no body: what its claims promise of what it gives, read by
    /// bounds as bounds on it. `None` for none.
    pub promises: Option<Promises>,
    pub takes: Vec<(String, Type)>,
    pub gives: Type,
    pub body: Option<Expression<Op>>,
    pub rows: Vec<(Vec<Value>, Value)>,
    /// The ranges of what it takes and gives: a call with a value
    /// outside one has none.
    pub ranges: Ranged,
}

/// The ranges of a function's types: of what it takes, by name, and of
/// what it gives, with its name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ranged {
    pub takes: BTreeMap<String, Range>,
    pub gives: Option<(String, Range)>,
    /// The name of what it gives, `q` of `-> q: integer`: its label in
    /// `calls(f)`. Empty when not told: then `gives`.
    pub named: String,
}

impl Callee {
    /// The label of what it gives in `calls(f)`.
    pub fn gives_name(&self) -> &str {
        match self.ranges.named.is_empty() {
            true => "gives",
            false => &self.ranges.named,
        }
    }
}

/// What a function with no body promises: its claims, each by its path,
/// over what it takes and `gives`, the name of what it gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Promises {
    pub gives: String,
    pub claims: Vec<(String, Expression<Op>)>,
}

/// A row `given f(args) -> v`: each argument written, or `None` for `_`.
type GivenRow = (Vec<Option<Value>>, Value);

/// The functions calls can name, each by its path. Only `with` makes
/// one with functions, and it checks them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Calls {
    callees: BTreeMap<String, Callee>,
    /// What a reading is given, by path, at points: a value of the world
    /// a measurement or a row of an evals test saw, of a function with
    /// no body. Read before its rows, and never compared with them here.
    /// An argument `None` is any value (`_`, finding 30).
    given: BTreeMap<String, Vec<GivenRow>>,
    /// How far a computation through calls may go.
    budget: Budget,
    /// The model's arithmetic setting.
    arithmetic: Arithmetic,
    memo: Box<Memo>,
}

/// The inputs every call the body of the function at `path` makes to
/// itself takes a part of, at that input's place, taken apart by a
/// `match`: structural recursion on any of them ends (trees, the user's
/// go 12:33). Lean and Coq take recursion on this guard, one input for
/// all the calls. Every input when it calls itself nowhere.
pub fn decreasing(takes: &[(String, Type)], body: &Expression<Op>, path: &str) -> BTreeSet<usize> {
    /// A name in scope: an input at its place, a part of one, or other.
    #[derive(Clone, Copy, PartialEq)]
    enum Is {
        Input(usize),
        Part(usize),
        Other,
    }
    type Scope = Vec<(String, Is)>;
    fn is(scope: &Scope, e: &Expression<Op>) -> Is {
        match e {
            Expression::Name(n) => scope
                .iter()
                .rev()
                .find(|(m, _)| m == n)
                .map_or(Is::Other, |(_, k)| *k),
            // An element of a sequence that is a part of an input is a
            // part of it too: `args[i]` of `Apply(o, args)` (a nested
            // tree, as Lean and Coq take it; the user, 2026-11-30).
            Expression::Apply(Op::Index, args) if args.len() == 2 => match is(scope, &args[0].body) {
                Is::Part(k) => Is::Part(k),
                _ => Is::Other,
            },
            // A field of a part is a part: `a.body` of an `Arg` the list
            // of a node holds.
            Expression::Apply(Op::Field(_), args) if args.len() == 1 => match is(scope, &args[0].body) {
                Is::Part(k) => Is::Part(k),
                _ => Is::Other,
            },
            _ => Is::Other,
        }
    }
    fn walk(e: &Expression<Op>, scope: &mut Scope, path: &str, left: &mut BTreeSet<usize>) {
        let Expression::Apply(op, args) = e else {
            return;
        };
        if matches!(op, Op::Call(g, _) if g == path) {
            left.retain(|&k| {
                args.get(k)
                    .is_some_and(|a| a.binds.is_empty() && is(scope, &a.body) == Is::Part(k))
            });
        }
        // What a match takes apart from an input, or from a part of
        // one, is a part of that input.
        let taken = match (op, args.first()) {
            (Op::Match(_), Some(a)) => match is(scope, &a.body) {
                Is::Input(k) | Is::Part(k) => Is::Part(k),
                Is::Other => Is::Other,
            },
            // Each value a fold goes through, of a sequence that is a
            // part of an input, is a part of it.
            (Op::Fold, Some(a)) => match is(scope, &a.body) {
                Is::Part(k) => Is::Part(k),
                _ => Is::Other,
            },
            _ => Is::Other,
        };
        for (i, a) in args.iter().enumerate() {
            let depth = scope.len();
            let mut binds: Vec<(String, Is)> = a.binds.iter().map(|b| (b.clone(), Is::Other)).collect();
            match (op, i) {
                (Op::Match(_), i) if i >= 1 => binds.iter_mut().for_each(|b| b.1 = taken),
                // The value, first; what is carried is not a part.
                (Op::Fold, 2) => {
                    if let Some(b) = binds.first_mut() {
                        b.1 = taken;
                    }
                }
                _ => {}
            }
            scope.extend(binds);
            walk(&a.body, scope, path, left);
            scope.truncate(depth);
        }
    }
    let mut scope: Scope = takes
        .iter()
        .enumerate()
        .map(|(k, (n, _))| (n.clone(), Is::Input(k)))
        .collect();
    let mut left: BTreeSet<usize> = (0..takes.len()).collect();
    walk(body, &mut scope, path, &mut left);
    left
}

/// Its calls to itself all end: structural recursion on one input.
pub fn structural(takes: &[(String, Type)], body: &Expression<Op>, path: &str) -> bool {
    !decreasing(takes, body, path).is_empty()
}

impl Calls {
    /// These functions, with this budget.
    pub fn budget(mut self, budget: Budget) -> Calls {
        self.budget = budget;
        self.memo = Box::default();
        self
    }
    /// These functions, with this arithmetic.
    pub fn arithmetic(mut self, arithmetic: Arithmetic) -> Calls {
        self.arithmetic = arithmetic;
        self.memo = Box::default();
        self
    }
    /// The promises `Ranges` read as bounds since this was last asked,
    /// by path: what a result by bounds is given.
    pub fn read(&self) -> BTreeSet<String> {
        std::mem::take(&mut *self.memo.read.lock().unwrap_or_else(|e| e.into_inner()))
    }
    /// Enter a call of `f`: `Err` when it would pass the budget. The
    /// first call from outside starts the count of steps.
    fn enter(&self, f: &str) -> Result<Active<'_>, Fault<Undefined>> {
        use std::sync::atomic::Ordering::SeqCst;
        let levels = {
            let mut heights = self.memo.heights.lock().unwrap_or_else(|e| e.into_inner());
            *heights.entry(f.to_string()).or_insert_with(|| {
                self.callees
                    .get(f)
                    .and_then(|c| c.body.as_ref())
                    .map_or(1, height)
            })
        };
        let before = self.memo.depth.fetch_add(levels, SeqCst);
        let active = Active {
            memo: &self.memo,
            levels,
        };
        if before == 0 {
            self.memo.steps.store(0, SeqCst);
        }
        let steps = self.memo.steps.fetch_add(1, SeqCst) + 1;
        if before + levels > self.budget.depth {
            return Err(Fault::Op(Undefined::Budget(format!(
                "the depth budget, {} levels of bodies through calls, reached at `{f}`",
                self.budget.depth
            ))));
        }
        if steps > self.budget.steps {
            return Err(Fault::Op(Undefined::Budget(format!(
                "the step budget, {} calls, reached at `{f}`",
                self.budget.steps
            ))));
        }
        Ok(active)
    }
    /// These functions, or `Err` with the paths of those refused: a
    /// function that calls itself, however far; two arguments of one
    /// name; a body that does not check to what it gives, from what it
    /// takes; a row that is not of its types; a body or a row while its
    /// types name a parameter, which no value is of; and a function that
    /// calls one refused or unknown; two rows at one point that give
    /// different values (a function gives one value at a point). Beside
    /// a body, rows are kept and never read (`agree` compares them with
    /// it, A002).
    pub fn with(callees: BTreeMap<String, Callee>) -> Result<Calls, BTreeSet<String>> {
        let names: Vec<&String> = callees.keys().collect();
        let place: BTreeMap<&String, usize> =
            names.iter().enumerate().map(|(i, n)| (*n, i)).collect();
        let mut out = vec![Vec::new(); names.len()];
        let mut refused = BTreeSet::new();
        for (i, callee) in callees.values().enumerate() {
            // A function the library lacks is refused by its type, below.
            for called in callee.body.iter().flat_map(called) {
                out[i].extend(place.get(&called).copied());
            }
        }
        // On a cycle: in a component of two or more, or calling itself.
        let component = components(&out);
        let mut size = vec![0usize; names.len()];
        for &c in &component {
            size[c] += 1;
        }
        for (i, name) in names.iter().enumerate() {
            let callee = &callees[*name];
            let own = out[i].contains(&i)
                && !callee
                    .body
                    .as_ref()
                    .is_some_and(|b| structural(&callee.takes, b, name));
            if size[component[i]] > 1 || own {
                refused.insert((*name).clone());
            }
        }
        let standard = Simulation {
            calls: Arc::new(Calls {
                callees: callees.clone(),
                ..Calls::default()
            }),
        };
        let exact = Exact::default();
        for (name, callee) in &callees {
            let open = callee.gives.open() || callee.takes.iter().any(|(_, t)| t.open());
            let inputs: BTreeMap<String, Type> = callee.takes.iter().cloned().collect();
            let distinct = inputs.len() == callee.takes.len();
            let body = callee.body.as_ref().is_none_or(|body| {
                !refused.contains(name)
                    && check(&standard, &inputs, body) == Some(callee.gives.clone())
            });
            let row = |(at, gives): &(Vec<Value>, Value)| {
                at.len() == callee.takes.len()
                    && at
                        .iter()
                        .zip(&callee.takes)
                        .all(|(v, (_, t))| exact.has_type(v, t))
                    && exact.has_type(gives, &callee.gives)
            };
            let bare = callee.body.is_none() && callee.rows.is_empty();
            let one_value = callee.rows.iter().enumerate().all(|(i, (at, gives))| {
                callee.rows[i + 1..]
                    .iter()
                    .all(|(other, g)| other != at || g == gives)
            });
            if !distinct || !body || !callee.rows.iter().all(row) || !one_value || (open && !bare) {
                refused.insert(name.clone());
            }
        }
        // And whatever calls one refused, however far: one walk back
        // along the calls.
        let mut back = vec![Vec::new(); names.len()];
        for (from, to) in out.iter().enumerate() {
            for &to in to {
                back[to].push(from);
            }
        }
        let mut walk: Vec<usize> = (0..names.len())
            .filter(|&i| refused.contains(names[i]))
            .collect();
        while let Some(node) = walk.pop() {
            for &from in &back[node] {
                if refused.insert(names[from].clone()) {
                    walk.push(from);
                }
            }
        }
        match refused.is_empty() {
            true => Ok(Calls {
                callees,
                ..Calls::default()
            }),
            false => Err(refused),
        }
    }
    /// These functions, with `gives` given for `path` at `at`: read
    /// first, before its rows. Only a function with no body takes a
    /// value so, of its types (none of them a parameter): else `Err`,
    /// with the functions as they were. A body is what the function
    /// gives, and `Ranges` reads it, not what was given.
    pub fn given(self, path: &str, at: Vec<Value>, gives: Value) -> Result<Calls, Calls> {
        self.given_any(path, at.into_iter().map(Some).collect(), gives)
    }
    /// `given`, an argument `None` standing for any value (`_`): a call
    /// at arguments some row gives with each written is read first, then
    /// one with `_`, the latest given first.
    pub fn given_any(
        mut self,
        path: &str,
        at: Vec<Option<Value>>,
        gives: Value,
    ) -> Result<Calls, Calls> {
        let exact = Exact::default();
        let fits = self.callees.get(path).is_some_and(|c| {
            c.body.as_ref().is_none_or(crate::holes::calls_hole)
                && !c.gives.open()
                && c.takes.iter().all(|(_, t)| !t.open())
                && at.len() == c.takes.len()
                && at
                    .iter()
                    .zip(&c.takes)
                    .all(|(v, (_, t))| v.as_ref().is_none_or(|v| exact.has_type(v, t)))
                && exact.has_type(&gives, &c.gives)
        });
        if !fits {
            return Err(self);
        }
        self.memo = Box::default();
        self.given
            .entry(path.to_string())
            .or_default()
            .insert(0, (at, gives));
        Ok(self)
    }
    /// These functions, with what the system gave for `path` at `at`
    /// read before its body: a test of an evals block judged on the
    /// system's run of its `when`s. A function with no body takes it as
    /// `given` does.
    pub fn measured(mut self, path: &str, at: Vec<Value>, gives: Value) -> Calls {
        if !self.callees.contains_key(path) {
            return self;
        }
        self.memo = Box::default();
        self.given
            .entry(path.to_string())
            .or_default()
            .insert(0, (at.into_iter().map(Some).collect(), gives));
        self
    }
    /// With one more promise of the function with no body at `path`, at
    /// `at`, a claim over what it takes and gives (dry run, `mitra
    /// search` checking the condition it found). `None` for a function
    /// with a body or none.
    pub fn promised(&self, path: &str, at: &str, holds: Expression<Op>) -> Option<Calls> {
        let mut c = self.clone();
        let callee = c.callees.get_mut(path)?;
        if callee.body.is_some() {
            return None;
        }
        let gives = callee.gives_name().to_string();
        callee
            .promises
            .get_or_insert(Promises { gives, claims: vec![] })
            .claims
            .push((at.to_string(), holds));
        c.memo = Box::default();
        Some(c)
    }
    /// The function at `path`.
    pub fn get(&self, path: &str) -> Option<&Callee> {
        self.callees.get(path)
    }
    /// Every function, by path.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &Callee)> {
        self.callees.iter()
    }
}

/// The names of the type parameters `t` names.
pub fn params_in(t: &Type, out: &mut BTreeSet<String>) {
    match t {
        Type::Param { name, .. } => {
            out.insert(name.clone());
        }
        Type::Record(r) => {
            r.args.iter().for_each(|a| params_in(a, out));
            r.fields.iter().for_each(|(_, f)| params_in(f, out));
        }
        Type::Enum(e) => e.args.iter().for_each(|a| params_in(a, out)),
        Type::Seq(t) | Type::Encoded(t) => params_in(t, out),
        Type::Fn(ts, g) => {
            ts.iter().for_each(|t| params_in(t, out));
            params_in(g, out)
        }
        _ => {}
    }
}

/// The paths a body calls, each once.
fn called(body: &Expression<Op>) -> BTreeSet<String> {
    let (mut found, mut todo) = (BTreeSet::new(), vec![body]);
    while let Some(e) = todo.pop() {
        if let Expression::Apply(op, args) = e {
            if let Op::Call(f, _) = op {
                found.insert(f.clone());
            }
            todo.extend(args.iter().map(|a| &a.body));
        }
    }
    found
}

/// The simulation standard: its types, the type of each operation, and
/// the functions a call can name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Simulation {
    pub calls: Arc<Calls>,
}

/// Text and letters: ordered by their bytes, as Rust orders `str`.
fn ordered(t: &Type) -> bool {
    matches!(t, Type::Char) || matches!(t, Type::Encoded(c) if **c == Type::Char)
}

fn number(t: &Type) -> bool {
    matches!(
        t,
        Type::Int
            | Type::Real
            | Type::Machine(_)
            | Type::Param {
                bound: Bound::Number,
                ..
            }
    )
}

impl Standard for Simulation {
    type Type = Type;
    type Op = Op;
    fn binds(&self, op: &Op, i: usize, before: &[Type]) -> Vec<Type> {
        match (op, i, before) {
            (Op::Let, 1, [t]) => vec![t.clone()],
            (Op::All, 2, _) => vec![Type::Int],
            (Op::Every(ts), 0, []) => ts.clone(),
            // Of a text too, so that its block types and check says
            // where the loop goes wrong: `gives` takes a sequence only.
            (Op::Fold, 2, [Type::Seq(t) | Type::Encoded(t), start]) => {
                let mut binds = vec![(**t).clone()];
                binds.extend(carried(start));
                binds
            }
            (Op::Until, 1 | 2, [start, ..]) => carried(start),
            (Op::Route(r), i, _) if matches!(r.kind, RouteKind::Always) && i + 1 == r.arity() => {
                r.binder_types(&self.calls).unwrap_or_default()
            }
            (Op::Match(e), i, _) if i >= 1 => e
                .variants
                .get(i - 1)
                .map(|(_, ts)| ts.clone())
                .unwrap_or_default(),
            _ => vec![],
        }
    }
    fn gives(&self, op: &Op, takes: &[Type]) -> Option<Type> {
        use Type::{Int, Real, Truth};
        Some(match (op, takes) {
            (Op::Truth(_), []) => Truth,
            (Op::Int(_), []) => Int,
            (Op::Real(_), []) => Real,
            (Op::Hole(t), []) => t.clone(),
            (Op::Not, [Truth]) | (Op::And | Op::Or, [Truth, Truth]) => Truth,
            (Op::Add | Op::Sub | Op::Mul, [a, b]) if number(a) && a == b => a.clone(),
            (Op::Div, [Real, Real]) => Real,
            (Op::Div | Op::Rem, [Int, Int]) => Int,
            (Op::Less | Op::AtMost, [a, b]) if number(a) && a == b => Truth,
            (Op::Equal, [a, b]) if a == b => Truth,
            (Op::Within, [a, b, c]) if number(a) && a == b && b == c => Truth,
            (Op::If, [Truth, a, b]) if a == b => a.clone(),
            (Op::Make(r), fields) if fits_fields(fields, r, |t, f| t == f) => {
                Type::Record(r.clone())
            }
            (Op::Field(name), [Type::Record(r)]) => r.field(name)?.1.clone(),
            (Op::Let, [_, t]) => t.clone(),
            (Op::All, [Int, Int, Truth]) => Truth,
            (Op::Every(_), [Truth]) => Truth,
            (Op::Variant(e, i), holds)
                if e.variants
                    .get(*i)
                    .is_some_and(|(_, ts)| ts.as_slice() == holds) =>
            {
                Type::Enum(e.clone())
            }
            (Op::Match(e), [Type::Enum(t), arms @ ..])
                if e == t
                    && !arms.is_empty()
                    && arms.len() == e.variants.len()
                    && arms.iter().all(|a| a == &arms[0]) =>
            {
                arms[0].clone()
            }
            (Op::Seq(t), holds) if holds.iter().all(|h| h == t) => Type::Seq(Box::new(t.clone())),
            (Op::Len, [Type::Seq(_) | Type::Encoded(_)]) => Int,
            (Op::Index, [Type::Seq(t), Int]) => (**t).clone(),
            (Op::Index, [Type::Encoded(_), Int]) => Type::Byte,
            (Op::Text(_), []) => Type::Encoded(Box::new(Type::Char)),
            (Op::Char(_), []) => Type::Char,
            (Op::Join, [a @ (Type::Seq(_) | Type::Encoded(_)), b]) if a == b => a.clone(),
            (Op::StartsWith | Op::EndsWith, [Type::Seq(_) | Type::Encoded(_), _]) if takes[0] == takes[1] => Truth,
            (Op::Contains, [Type::Encoded(_), _]) if takes[0] == takes[1] => Truth,
            (Op::Decoded, [a @ Type::Seq(_)]) => a.clone(),
            (Op::Decoded, [Type::Encoded(c)]) if **c == Type::Char => Type::Seq(Box::new(Type::Char)),
            (Op::Fold, [Type::Seq(_), start, next]) if next_fits(start, next) => start.clone(),
            (Op::Until, [start, Truth, next]) if next_fits(start, next) => start.clone(),
            (Op::Less | Op::AtMost, [a, b]) if ordered(a) && a == b => Truth,
            (Op::Fixed(m, n), []) if m.holds(n) => Type::Machine(*m),
            (Op::Div | Op::Rem, [Type::Machine(a), Type::Machine(b)]) if a == b => Type::Machine(*a),
            (Op::Widen(None), [Type::Machine(_)]) => Int,
            (Op::Widen(Some(m)), [Type::Machine(from)]) if m.widens(*from) => Type::Machine(*m),
            (Op::Narrow(m), [Int]) => Type::Machine(*m),
            (Op::As(None), [Int | Type::Machine(_)]) => Int,
            (Op::As(Some(m)), [Int | Type::Machine(_)]) => Type::Machine(*m),
            (Op::Calls(f), []) => return calls_type(self.calls.get(f)?),
            (Op::Traced, [t]) => t.clone(),
            (Op::Route(r), takes) => {
                if takes.len() != r.arity() {
                    return None;
                }
                for p in std::iter::once(&r.call).chain(r.after.iter()) {
                    let callee = self.calls.get(&p.f)?;
                    if p.args.len() != callee.takes.len() {
                        return None;
                    }
                    for (pat, t) in p.places(&callee.takes, &callee.gives) {
                        if let Pat::Is(k) = pat {
                            if takes.get(*k) != Some(&t) {
                                return None;
                            }
                        }
                    }
                }
                r.binder_types(&self.calls)?;
                match r.kind {
                    RouteKind::Count(_) if takes[0] != Int => return None,
                    RouteKind::Always if takes.last() != Some(&Truth) => return None,
                    _ => {}
                }
                Truth
            }
            (Op::Generic(f, given, _), takes) => {
                let callee = self.calls.get(f)?;
                let given: BTreeMap<String, Type> = given.iter().cloned().collect();
                let fits = takes.len() == callee.takes.len()
                    && takes.iter().zip(&callee.takes).all(|(t, (_, u))| u.given(&given).told_as(t));
                return fits.then(|| callee.gives.given(&given));
            }
            (Op::Call(f, _), takes) => {
                let callee = self.calls.get(f)?;
                if takes.len() != callee.takes.len() {
                    return None;
                }
                if takes.iter().zip(&callee.takes).all(|(t, (_, u))| t == u) {
                    return Some(callee.gives.clone());
                }
                // A function with type parameters: each told by what it
                // is given, as Rust infers them.
                let mut learnt = BTreeMap::new();
                let fits = takes
                    .iter()
                    .zip(&callee.takes)
                    .all(|(t, (_, u))| u.learn(t, &mut learnt));
                // An associated type is its owner's: with `Self` a
                // parameter `S`, `Self::Op` is `S::Op`, nothing else.
                let owned = learnt.iter().all(|(k, t)| match k.rsplit_once("::") {
                    Some((owner, x)) => match learnt.get(owner) {
                        Some(Type::Param { name, .. }) => {
                            matches!(t, Type::Param { name: n, .. } if *n == format!("{name}::{x}"))
                        }
                        _ => true,
                    },
                    None => true,
                });
                // Each parameter of the callee its result names is told.
                let mut left = BTreeSet::new();
                params_in(&callee.gives, &mut left);
                let told = left.iter().all(|p| learnt.contains_key(p));
                let gives = callee.gives.given(&learnt);
                return (fits && owned && !learnt.is_empty() && told && !gives.open()).then_some(gives);
            }
            _ => return None,
        })
    }
}

/// There are as many of `these` as `r` has fields, and each is right
/// for its field's type.
fn fits_fields<X>(these: &[X], r: &Record, right: impl Fn(&X, &Type) -> bool) -> bool {
    these.len() == r.fields.len() && these.iter().zip(&r.fields).all(|(x, (_, f))| right(x, f))
}

/// The exact reading: values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Exact {
    pub calls: Arc<Calls>,
    /// When kept, each call to a function with no body, in the order
    /// the run made it (BDD step 2): what the run did to the world.
    pub log: Log,
    /// The symbolic run this reading is part of, when one is.
    pub run: crate::symbolic::Handle,
}

/// The calls a run made, in order: to functions with no body, and to
/// those with one (finding 14), each with what it gave once it ends.
/// Kept only when asked, `Log::kept()`; any two are equal, as it says
/// nothing of the reading. Once sealed (`Op::Traced`), what a route form
/// reads of it stops there.
#[derive(Clone, Debug, Default)]
pub struct Log(Option<Arc<std::sync::Mutex<Trace>>>);

#[derive(Debug, Default)]
struct Trace {
    calls: Vec<Logged>,
    sealed: Option<usize>,
    /// Calls with a body begun and not ended: how deep the run is.
    open: usize,
    /// Each `if` and `match` decided, in order, with how deep: an `if`
    /// 0 (then) or 1 (else), a `match` 2 + its arm. Those at depth 1 are
    /// the decisions of the function first called: its path (the user's
    /// D, 2026-12-05).
    branches: Vec<(usize, u32)>,
}

/// One call of a log: the call, whether the function has a body, what
/// it gave, once it ended with a value, and when it ended: how many
/// calls the run had begun then; else why it gave no value.
#[derive(Clone, Debug, PartialEq)]
pub struct Logged {
    pub made: Made,
    pub body: bool,
    pub gave: Option<Value>,
    pub ended: Option<usize>,
    pub fault: Option<String>,
    /// Where the call is written, in the body of the call that made it.
    pub site: Site,
}

/// A call made: the path of the function, and its arguments.
pub type Made = (String, Vec<Value>);

impl PartialEq for Log {
    fn eq(&self, _: &Log) -> bool {
        true
    }
}
impl Eq for Log {}

impl Log {
    /// A log that keeps the calls.
    pub fn kept() -> Log {
        Log(Some(Arc::default()))
    }
    /// Whether it keeps the calls.
    pub fn keeps(&self) -> bool {
        self.0.is_some()
    }
    /// The calls to functions with no body kept so far, in order; none
    /// when not kept.
    pub fn calls(&self) -> Vec<(String, Vec<Value>)> {
        self.made(false)
    }
    /// The calls to functions with a body kept so far, in order: the
    /// way the model's run went (finding 14).
    pub fn bodies(&self) -> Vec<(String, Vec<Value>)> {
        self.made(true)
    }
    /// How many calls it kept.
    fn len(&self) -> usize {
        match &self.0 {
            Some(l) => l.lock().unwrap_or_else(|e| e.into_inner()).calls.len(),
            None => 0,
        }
    }
    /// The calls kept from place `from` on, their `ended` counted from
    /// `from`.
    fn since(&self, from: usize) -> Vec<Logged> {
        match &self.0 {
            Some(l) => {
                let t = l.lock().unwrap_or_else(|e| e.into_inner());
                t.calls[from.min(t.calls.len())..]
                    .iter()
                    .map(|c| Logged { ended: c.ended.map(|e| e - from), ..c.clone() })
                    .collect()
            }
            None => vec![],
        }
    }
    /// Calls `since` gave, kept again from here.
    fn replay(&self, made: Vec<Logged>) {
        if let Some(l) = &self.0 {
            let mut t = l.lock().unwrap_or_else(|e| e.into_inner());
            let base = t.calls.len();
            t.calls.extend(made.into_iter().map(|c| Logged { ended: c.ended.map(|e| e + base), ..c }));
        }
    }
    /// Every call kept, up to the seal if there is one: the run's trace.
    pub fn trace(&self) -> Vec<Logged> {
        match &self.0 {
            Some(l) => {
                let t = l.lock().unwrap_or_else(|e| e.into_inner());
                let end = t.sealed.unwrap_or(t.calls.len()).min(t.calls.len());
                t.calls[..end].to_vec()
            }
            None => vec![],
        }
    }
    fn made(&self, body: bool) -> Vec<(String, Vec<Value>)> {
        match &self.0 {
            Some(l) => l
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .calls
                .iter()
                .filter(|c| c.body == body)
                .map(|c| c.made.clone())
                .collect(),
            None => vec![],
        }
    }
    #[inline(never)]
    fn push(&self, f: &str, args: &[Value], body: bool, site: Site) -> Option<usize> {
        let l = self.0.as_ref()?;
        let mut t = l.lock().unwrap_or_else(|e| e.into_inner());
        t.open += usize::from(body);
        t.calls.push(Logged {
            made: (f.to_string(), args.to_vec()),
            body,
            gave: None,
            ended: None,
            fault: None,
            site,
        });
        Some(t.calls.len() - 1)
    }
    #[inline(never)]
    fn gave(&self, at: Option<usize>, gives: &Exactly) {
        if let (Some(l), Some(at)) = (&self.0, at) {
            let mut t = l.lock().unwrap_or_else(|e| e.into_inner());
            let ended = t.calls.len();
            if t.calls.get(at).is_some_and(|c| c.body && c.ended.is_none()) {
                t.open = t.open.saturating_sub(1);
            }
            if let Some(c) = t.calls.get_mut(at) {
                c.ended = Some(ended);
                match gives {
                    Ok(v) => c.gave = Some(v.clone()),
                    Err(e) => c.fault = Some(fault_said(e)),
                }
            }
        }
    }
    /// An `if` or a `match` decided here: `choice` as `Trace::branches`.
    fn branch(&self, choice: u32) {
        if let Some(l) = &self.0 {
            let mut t = l.lock().unwrap_or_else(|e| e.into_inner());
            let depth = t.open;
            t.branches.push((depth, choice));
        }
    }
    /// The decisions of the function first called, in order: its path
    /// through its own `if`s and `match`es.
    pub fn own_path(&self) -> Vec<u32> {
        match &self.0 {
            Some(l) => l
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .branches
                .iter()
                .filter(|(d, _)| *d == 1)
                .map(|(_, c)| *c)
                .collect(),
            None => vec![],
        }
    }
    /// From now on, the trace route forms read ends here.
    pub fn seal(&self) {
        if let Some(l) = &self.0 {
            let mut t = l.lock().unwrap_or_else(|e| e.into_inner());
            if t.sealed.is_none() {
                t.sealed = Some(t.calls.len());
            }
        }
    }
}

impl Exact {
    /// A call of `f` at these values: its body run on them; or else what
    /// the reading was given there, else its row at them.
    /// Written at `site`: the trace keeps where.
    fn call_at(&self, f: &str, args: &[Value], site: Site) -> Exactly {
        let callee = self.calls.get(f).ok_or(Fault::Stuck)?;
        if args.len() != callee.takes.len() {
            return Err(Fault::Stuck);
        }
        for ((n, _), v) in callee.takes.iter().zip(args) {
            match callee.ranges.takes.get(n) {
                // Read there: one not known yet, in a symbolic run, is first.
                Some(range) if !range.holds(&self.run.resolve(v)?) => {
                    return Err(Fault::Op(Undefined::Outside(format!(
                        "`{f}` takes `{n}` in {range}, given {}",
                        crate::print::value(v)
                    ))))
                }
                _ => {}
            }
        }
        // A partial body a row gives at these arguments: what it gives
        // (the user's topic 2, E; agree reads whether its `_` can).
        // So too a function with a body the system was measured giving at
        // these arguments, when a test of an evals block is judged on
        // what the system gave (`Calls::measured`).
        if callee.body.is_some() {
            let given = self.calls.given.get(f).into_iter().flatten().find(|(at, _)| {
                at.len() == args.len() && at.iter().zip(args).all(|(a, v)| a.as_ref().is_none_or(|a| a == v))
            });
            if let Some((_, gives)) = given {
                let at = self.log.push(f, args, false, site);
                let gives = Ok(gives.clone());
                self.log.gave(at, &gives);
                return gives;
            }
        }
        if let Some(body) = &callee.body {
            let at = self.log.push(f, args, true, site);
            let gives = self.body(f, callee, body, args);
            self.log.gave(at, &gives);
            return match (&gives, &callee.ranges.gives) {
                (Ok(v), Some((q, range))) if !range.holds(&self.run.resolve(v)?) => {
                    Err(Fault::Op(Undefined::Outside(format!(
                        "`{f}` gives `{q}` in {range}, and its body gives {}",
                        crate::print::value(v)
                    ))))
                }
                _ => gives,
            };
        }
        let at = self.log.push(f, args, false, site);
        let gives = self.opaque(f, callee, args);
        self.log.gave(at, &gives);
        gives
    }
    /// A call of a function with no body: what the reading was given
    /// there, else its row; in a symbolic run, else an unknown value.
    #[inline(never)]
    fn opaque(&self, f: &str, callee: &Callee, args: &[Value]) -> Exactly {
        let given: Vec<_> = self.calls.given.get(f).into_iter().flatten().collect();
        // An unknown argument compared with a written one: known first.
        let written_rows = given.iter().any(|(at, _)| at.iter().any(Option::is_some)) || !callee.rows.is_empty();
        let resolved;
        let args = match written_rows && args.iter().any(crate::symbolic::holds_unknown) {
            true => {
                resolved = args.iter().map(|v| self.run.deep(v)).collect::<Result<Vec<_>, _>>()?;
                &resolved[..]
            }
            false => args,
        };
        let written = |at: &[Option<Value>]| {
            at.len() == args.len() && at.iter().zip(args).all(|(a, v)| a.as_ref() == Some(v))
        };
        let any = |at: &[Option<Value>]| {
            at.len() == args.len()
                && at
                    .iter()
                    .zip(args)
                    .all(|(a, v)| a.as_ref().is_none_or(|a| a == v))
        };
        if let Some((_, gives)) = given.iter().find(|(at, _)| written(at)) {
            return Ok(gives.clone());
        }
        // Givens with `_` that match here and give two values: which
        // one is meant is not said, so no value (red team, 2026-11-28:
        // the latest written was taken, silently).
        let mut matching = given.iter().filter(|(at, _)| any(at));
        if let Some((_, gives)) = matching.next() {
            if let Some((_, other)) = matching.find(|(_, g)| g != gives) {
                let call = format!("{f}({})", args.iter().map(crate::print::value).collect::<Vec<_>>().join(", "));
                return Err(Fault::Op(Undefined::Ambiguous(format!(
                    "two givens with `_` match `{call}`, giving {} and {}",
                    crate::print::value(other),
                    crate::print::value(gives)
                ))));
            }
            return Ok(gives.clone());
        }
        match callee.rows.iter().find(|(at, _)| at.as_slice() == args) {
            Some((_, gives)) => Ok(gives.clone()),
            // `()` is the one value of its type: a call made for what it
            // does gives it, with no row (BDD step 2).
            None if callee.gives == tuple(vec![]) => Ok(Value::Record(
                Record {
                    name: String::new(),
                    args: vec![],
                    fields: vec![].into(),
                },
                vec![],
            )),
            None => match self.run.unknown_for(f, args, &callee.gives) {
                Some(id) => Ok(Value::Unknown(id)),
                None => Err(Fault::Op(Undefined::Unknown(f.to_string()))),
            },
        }
    }
    /// A call's body read at `args`, remembered.
    fn body(&self, f: &str, callee: &Callee, body: &Expression<Op>, args: &[Value]) -> Exactly {
        {
            let key = (f.to_string(), args.to_vec());
            let memo = &self.calls.memo.exact;
            // A run whose calls are kept runs each body: one remembered
            // would make its calls unseen.
            let kept = self.log.0.is_some() || self.run.active();
            if let Some(known) = memo.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
                if !kept {
                    return known.clone();
                }
            }
            // In a symbolic run, a call at known arguments that touched
            // no unknown on an earlier run gives the same: taken from
            // there, its calls kept again (the user's S12).
            let pure = self.run.active() && !args.iter().any(|a| crate::symbolic::holds_unknown(a) || !known(a));
            if pure {
                if let Some((gave, made)) = self.run.remembered(f, args) {
                    self.log.replay(made);
                    return Ok(gave);
                }
            }
            let (touched, from) = (self.run.touched(), self.log.len());
            let active = self.calls.enter(f)?;
            let names = callee.takes.iter().map(|(n, _)| n.clone());
            let gives = held_in(f, eval(self, &names.zip(args.iter().cloned()).collect(), body));
            drop(active);
            // Only where its calls were kept: one first made unseen (in
            // a promise) would stand later for a call whose calls are
            // read, with none (red team, 2026-11-28).
            if pure && self.log.0.is_some() && self.run.touched() == touched {
                if let Ok(v) = &gives {
                    if !crate::symbolic::holds_unknown(v) {
                        self.run.remember(f, args, v.clone(), self.log.since(from));
                    }
                }
            }
            // A budget reached depends on the way here: not remembered.
            if !kept && !matches!(gives, Err(Fault::Op(Undefined::Budget(_)))) {
                memo.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(key, gives.clone());
            }
            gives
        }
    }
}

type Exactly = Outcome<Value, Undefined>;

/// What a truth decides, or why it does not.
fn decides(h: &crate::symbolic::Handle, test: &Exactly) -> Result<bool, Fault<Undefined>> {
    match test {
        Ok(Value::Truth(b)) => Ok(*b),
        Ok(v @ Value::Unknown(_)) => decides(h, &h.resolve(v)),
        Ok(_) => Err(Fault::Stuck),
        Err(fault) => Err(fault.clone()),
    }
}

/// `xs.fold(start) { x -> next }`, exactly.
#[inline(never)]
fn fold_exactly(
    xs: &Exactly,
    start: &Exactly,
    run: &mut dyn FnMut(usize, &[Exactly]) -> Exactly,
) -> Exactly {
    let Value::Seq(_, holds) = xs.clone()? else {
        return Err(Fault::Stuck);
    };
    let mut carried = start.clone()?;
    for x in holds {
        let mut binds = vec![Ok(x)];
        binds.extend(unpack(&carried));
        carried = repack(&carried, run(2, &binds)?);
    }
    Ok(carried)
}

/// `until(start, done) { next }`, exactly, at most `steps` turns.
#[inline(never)]
fn until_exactly(
    h: &crate::symbolic::Handle,
    start: &Exactly,
    steps: usize,
    run: &mut dyn FnMut(usize, &[Exactly]) -> Exactly,
) -> Exactly {
    let mut carried = start.clone()?;
    let mut turns = 0;
    // Brent's cycle finding: a state kept, put by again at each power
    // of two turns; one carried again can only go round again (finding
    // 39 G). No memory past one state, and a cycle is seen within twice
    // the turns to its end.
    let (mut kept, mut power, mut since): (Option<Value>, usize, usize) = (None, 1, 0);
    loop {
        if decides(h, &run(1, &unpack(&carried)))? {
            return Ok(carried);
        }
        if !known(&carried) {
            kept = None;
        } else if kept.as_ref() == Some(&carried) {
            return Err(Fault::Op(Undefined::EndlessRepeat {
                inside: None,
                state: crate::print::value(&carried),
                turns: since,
            }));
        } else if kept.is_none() || since == power {
            kept = Some(carried.clone());
            power *= 2;
            since = 0;
        }
        since += 1;
        turns += 1;
        if turns > steps {
            return Err(Fault::Op(Undefined::Budget(format!(
                "the step budget, {steps} turns of `until`, reached"
            ))));
        }
        carried = repack(&carried, run(2, &unpack(&carried))?);
    }
}

/// The values a loop's block is given: each of a labelled tuple, else
/// the one value carried.
fn unpack(carried: &Value) -> Vec<Exactly> {
    match carried {
        Value::Record(r, values) if r.labelled() => values.iter().cloned().map(Ok).collect(),
        v => vec![Ok(v.clone())],
    }
}

/// What a loop carries next: the block's values, by place, under the
/// labels of what it carried.
fn repack(carried: &Value, next: Value) -> Value {
    match (carried, next) {
        (Value::Record(r, _), Value::Record(n, values)) if r.labelled() && n.name.is_empty() => {
            Value::Record(r.clone(), values)
        }
        (_, next) => next,
    }
}

/// `then`, when it is a truth.
fn truth(h: &crate::symbolic::Handle, then: &Exactly) -> Exactly {
    decides(h, then).map(Value::Truth)
}

impl Reading for Exact {
    type Standard = Simulation;
    type Value = Value;
    type Fault = Undefined;

    fn has_type(&self, value: &Value, of: &Type) -> bool {
        match (value, of) {
            (Value::Truth(_), Type::Truth)
            | (Value::Int(_), Type::Int)
            | (Value::Real(_), Type::Real) => true,
            (Value::Record(r, values), Type::Record(t)) => {
                // Where a tree holds it, cut: the value's own fields.
                let t = if t.fields.is_empty() && t.name == r.name && t.args == r.args { r } else { t };
                r == t && fits_fields(values, t, |v, f| self.has_type(v, f))
            }
            (Value::Any(t), of) => t == of,
            (Value::Named(t, _), of) => t == of,
            // Known in part: each field it knows of its type, one not.
            (Value::Partial(r, values), Type::Record(t)) => {
                r == t
                    && values.iter().any(Option::is_none)
                    && fits_fields(values, t, |v, f| {
                        v.as_ref().is_none_or(|v| self.has_type(v, f))
                    })
            }
            (Value::Variant(e, i, holds), Type::Enum(t)) => {
                // Where a tree holds itself, the value's own variants.
                let t = if t.cut() { e } else { t };
                e == t
                    && t.variants.get(*i).is_some_and(|(_, ts)| {
                        ts.len() == holds.len()
                            && holds.iter().zip(ts).all(|(v, t)| self.has_type(v, t))
                    })
            }
            (Value::Seq(t, holds), Type::Seq(u)) => {
                same_but_cut(t, u) && holds.iter().all(|v| self.has_type(v, t))
            }
            (Value::Text(_), Type::Encoded(t)) => **t == Type::Char,
            (Value::Char(_), Type::Char) => true,
            (Value::Byte(_), Type::Byte) => true,
            (Value::Fixed(m, n), Type::Machine(t)) => m == t && m.holds(n),
            (Value::Unknown(id), t) => self.run.type_of(*id).is_some_and(|u| {
                &u == t || matches!((&u, t), (Type::Enum(a), Type::Enum(b)) if a.name == b.name && (a.cut() || b.cut()))
            }),
            _ => false,
        }
    }

    fn apply(&self, op: &Op, args: &[Exactly]) -> Exactly {
        // Two small frames, so that the large one is not held while a
        // callee's body runs.
        match op {
            Op::Call(f, site) => self.call_strict(f, *site, args),
            Op::Calls(_) | Op::Route(_) | Op::Traced => self.traced(op, args),
            _ => self.plain(op, args),
        }
    }

    fn bind(
        &self,
        op: &Op,
        args: &[Exactly],
        run: &mut dyn FnMut(usize, &[Exactly]) -> Exactly,
    ) -> Exactly {
        match (op, args) {
            (Op::Let, [value, _]) => run(1, std::slice::from_ref(value)),
            _ => self.bind_more(op, args, run),
        }
    }

    /// `if`, `&&` and `||` compute only the side they take: none when
    /// the test has no value, which is then what they give.
    #[inline(never)]
    fn needed(&self, op: &Op, i: usize, before: &[Exactly]) -> bool {
        let test = || match before.first().map(|v| self.run.resolved(v)) {
            Some(Ok(Value::Truth(b))) => Some(b),
            _ => None,
        };
        // The side an `if` or a `match` takes, noted once, before it runs:
        // the function's own way, in the order it is written.
        if i == 1 {
            match (op, before.first().map(|v| self.run.resolved(v))) {
                (Op::If, Some(Ok(Value::Truth(b)))) => self.log.branch(u32::from(!b)),
                (Op::Match(_), Some(Ok(Value::Variant(_, k, _)))) => self.log.branch(2 + k as u32),
                _ => {}
            }
        }
        match (op, i) {
            (Op::If, 1) | (Op::And, 1) => test() == Some(true),
            (Op::If, 2) | (Op::Or, 1) => test() == Some(false),
            // `match`: the arm of its variant only.
            (Op::Match(_), i) if i >= 1 => {
                matches!(before.first().map(|v| self.run.resolved(v)), Some(Ok(Value::Variant(_, k, _))) if i == 1 + k)
            }
            _ => true,
        }
    }
}

impl Exact {
    /// The binding operations but `let`, in a frame of their own: `let`
    /// is on the path of every level.
    #[inline(never)]
    fn bind_more(
        &self,
        op: &Op,
        args: &[Exactly],
        run: &mut dyn FnMut(usize, &[Exactly]) -> Exactly,
    ) -> Exactly {
        match (op, args) {
            (Op::All, [lo, hi, _]) => {
                all_exactly(&self.run, &self.run.resolved(lo), &self.run.resolved(hi), run)
            }
            // Every value of a finite type, each tried; over any other,
            // no value: a run cannot go through them all (the user's
            // quantifier, D; agree tries drawn values first).
            (Op::Every(ts), [_]) => {
                let Some(tuples) = every_value(ts, self.calls.budget.steps) else {
                    let shown: Vec<String> = ts.iter().map(crate::print::type_).collect();
                    return Err(Fault::Op(Undefined::Unknown(format!("all … : {}", shown.join(", ")))));
                };
                for t in tuples {
                    let given: Vec<Exactly> = t.into_iter().map(Ok).collect();
                    if !decides(&self.run, &run(0, &given))? {
                        return Ok(Value::Truth(false));
                    }
                }
                Ok(Value::Truth(true))
            }
            // Loops in frames of their own: this one is on the path of
            // every level.
            (Op::Fold, [xs, start, _]) => fold_exactly(&self.run.resolved(xs), start, run),
            (Op::Until, [start, _, _]) => until_exactly(&self.run, start, self.calls.budget.steps, run),
            (Op::Route(r), args) => {
                let mut cond = |given: &[Exactly]| run(r.arity() - 1, given);
                self.route(r, args, Some(&mut cond))
            }
            (Op::Match(_), [scrutinee, ..]) => match self.run.resolved(scrutinee) {
                // An arm that binds nothing was computed with the others
                // (`needed`): run again, its calls would be made twice.
                Ok(Value::Variant(_, i, holds)) if holds.is_empty() && args.get(1 + i).is_some_and(|a| a != &Err(Fault::Stuck)) => {
                    args[1 + i].clone()
                }
                Ok(Value::Variant(_, i, holds)) => {
                    let holds: Vec<Exactly> = holds.iter().cloned().map(Ok).collect();
                    run(1 + i, &holds)
                }
                Ok(_) => Err(Fault::Stuck),
                Err(fault) => Err(fault.clone()),
            },
            _ => Err(Fault::Stuck),
        }
    }
}

impl Exact {
    /// The operations on the trace of a run, in a frame of their own.
    #[inline(never)]
    fn traced(&self, op: &Op, args: &[Exactly]) -> Exactly {
        match op {
            Op::Calls(f) => self.calls_of(f),
            Op::Route(r) => self.route(r, args, None),
            _ => {
                self.log.seal();
                args.first().cloned().unwrap_or(Err(Fault::Stuck))
            }
        }
    }
    #[inline(never)]
    fn call_strict(&self, f: &str, site: Site, args: &[Exactly]) -> Exactly {
        self.call_at(f, &strict(args)?, site)
    }
    /// Every operation but a call.
    #[inline(never)]
    fn plain(&self, op: &Op, args: &[Exactly]) -> Exactly {
        match (op, args) {
            (Op::If, [test, then, otherwise]) => {
                return match decides(&self.run, test)? {
                    true => then.clone(),
                    false => otherwise.clone(),
                }
            }
            // A record with `..` made from another known in part, `R { a:
            // 1, ..r }`: its `..` not known, it is known in part too.
            (Op::Make(r), fields)
                if fields.len() == r.fields.len()
                    && fields.iter().zip(&r.fields).any(|(f, _)| f.is_err())
                    && fields.iter().zip(&r.fields).all(|(f, (n, _))| match f {
                        Ok(_) => true,
                        Err(Fault::Op(Undefined::Unknown(_))) => n == crate::model::REST,
                        Err(_) => false,
                    }) =>
            {
                let values: Vec<Option<Value>> = fields.iter().map(|f| f.clone().ok()).collect();
                let typed = values
                    .iter()
                    .zip(&r.fields)
                    .all(|(v, (_, t))| v.as_ref().is_none_or(|v| self.has_type(v, t)));
                return match typed {
                    true => Ok(Value::partial(r.clone(), values)),
                    false => Err(Fault::Stuck),
                };
            }
            // Arms that bind nothing: the one of its variant was computed.
            (Op::Match(_), [scrutinee, arms @ ..]) => {
                return match self.run.resolved(scrutinee) {
                    Ok(Value::Variant(_, i, _)) => {
                        arms.get(i).cloned().unwrap_or(Err(Fault::Stuck))
                    }
                    Ok(_) => Err(Fault::Stuck),
                    Err(fault) => Err(fault.clone()),
                }
            }
            (Op::And, [a, b]) => {
                return match decides(&self.run, a)? {
                    true => truth(&self.run, b),
                    false => Ok(Value::Truth(false)),
                }
            }
            (Op::Or, [a, b]) => {
                return match decides(&self.run, a)? {
                    true => Ok(Value::Truth(true)),
                    false => truth(&self.run, b),
                }
            }
            _ => {}
        }
        let args = strict(args)?;
        // One unknown beside itself: the same value, whatever it is,
        // with no case taken.
        if let (Op::Equal, [a, b]) = (op, args.as_slice()) {
            if a == b && crate::symbolic::holds_unknown(a) {
                return Ok(Value::Truth(true));
            }
        }
        let args_in = args.clone();
        let args = match op {
            // Made of its values as they are: nothing of them is read.
            Op::Make(_) | Op::Variant(..) | Op::Seq(_) | Op::Let => Ok(args),
            // Compared whole: known all through first.
            Op::Equal | Op::StartsWith | Op::EndsWith | Op::Contains => args.iter().map(|v| self.run.deep(v)).collect::<Result<Vec<Value>, _>>(),
            _ => args.iter().map(|v| self.run.resolve(v)).collect::<Result<Vec<Value>, _>>(),
        };
        // A split: what wanted the value goes with it, for the values
        // tried (the user's S11, `symbolic::Domain`).
        let args: Vec<Value> = match args {
            Err(Fault::Op(Undefined::Split(id))) => {
                self.run.wanted(id, op, &args_in);
                return Err(Fault::Op(Undefined::Split(id)));
            }
            args => args?,
        };
        // `_` of a row read: no one value (by bounds, any).
        let built = matches!(op, Op::Make(_) | Op::Variant(..) | Op::Seq(_) | Op::Let | Op::Equal);
        if !built && args.iter().any(|a| matches!(a, Value::Any(_))) {
            return Err(Fault::Op(Undefined::Unknown("_".to_string())));
        }
        use Value::{Int, Real, Truth};
        let how = self.calls.arithmetic;
        if let Some(fixed) = fixed_op(op, &args, how) {
            return fixed;
        }
        Ok(match (op, args.as_slice()) {
            (Op::Truth(b), []) => Truth(*b),
            (Op::Int(n), []) => Int(n.clone()),
            (Op::Real(q), []) => Real(q.clone()),
            (Op::Not, [Truth(a)]) => Truth(!a),
            (Op::Add, [Int(a), Int(b)]) => Int(a + b),
            (Op::Sub, [Int(a), Int(b)]) => Int(a - b),
            (Op::Mul, [Int(a), Int(b)]) => Int(a * b),
            (Op::Add, [Real(a), Real(b)]) => Real(a.plus(b)),
            (Op::Sub, [Real(a), Real(b)]) => Real(a.minus(b)),
            (Op::Mul, [Real(a), Real(b)]) => Real(a.times(b)),
            (Op::Div, [Real(a), Real(b)]) => match a.over(b) {
                Some(q) => Real(q),
                None => return Err(Fault::Op(Undefined::DivisionByZero)),
            },
            // Toward zero, `%` of the sign of `a`, as Rust's `i64`; or
            // down, as the model's setting says.
            (Op::Div | Op::Rem, [Int(_), Int(b)]) if b.is_zero() => {
                return Err(Fault::Op(Undefined::DivisionByZero))
            }
            (Op::Div, [Int(a), Int(b)]) => Int(how.divide(a, b).0),
            (Op::Rem, [Int(a), Int(b)]) => Int(how.divide(a, b).1),
            (Op::Less, [Int(a), Int(b)]) => Truth(a < b),
            (Op::Less, [Real(a), Real(b)]) => Truth(a < b),
            (Op::AtMost, [Int(a), Int(b)]) => Truth(a <= b),
            (Op::AtMost, [Real(a), Real(b)]) => Truth(a <= b),
            (Op::Equal, [a, b]) => match same(a, b) {
                Ok(yes) => Truth(yes),
                Err(g) => return Err(Fault::Op(Undefined::Unknown(g))),
            },
            (Op::Within, [Int(a), Int(b), Int(tol)]) => Truth((a - b).abs() <= *tol),
            (Op::Within, [Real(a), Real(b), Real(tol)]) => Truth(a.minus(b).abs() <= *tol),
            (Op::Make(r), fields) if fits_fields(fields, r, |v, f| self.has_type(v, f)) => {
                Value::Record(r.clone(), fields.to_vec())
            }
            (Op::Variant(e, i), holds)
                if e.variants.get(*i).is_some_and(|(_, ts)| {
                    ts.len() == holds.len()
                        && holds.iter().zip(ts).all(|(v, t)| self.has_type(v, t))
                }) =>
            {
                Value::Variant(e.clone(), *i, holds.to_vec())
            }
            (Op::Seq(t), holds) if holds.iter().all(|v| self.has_type(v, t)) => {
                Value::Seq(t.clone(), holds.to_vec())
            }
            (Op::Len, [Value::Seq(_, holds)]) => Int(BigInt::from(holds.len())),
            // Text: its bytes, as Rust's `str`.
            (Op::Text(s), []) => Value::Text(s.clone()),
            (Op::Char(c), []) => Value::Char(c.clone()),
            (Op::Len, [Value::Text(s)]) => Int(BigInt::from(s.len())),
            (Op::Index, [Value::Text(s), Int(i)]) => {
                match usize::try_from(i).ok().and_then(|k| s.as_bytes().get(k)) {
                    Some(b) => Value::Byte(*b),
                    None => {
                        return Err(Fault::Op(Undefined::Index(format!(
                            "the index is {i}, and the text holds {} bytes",
                            s.len()
                        ))))
                    }
                }
            }
            (Op::Join, [Value::Text(a), Value::Text(b)]) => Value::Text(format!("{a}{b}")),
            (Op::Join, [Value::Seq(t, a), Value::Seq(u, b)]) if t == u => {
                Value::Seq(t.clone(), [a.clone(), b.clone()].concat())
            }
            (Op::StartsWith, [Value::Text(a), Value::Text(b)]) => Truth(a.starts_with(b.as_str())),
            (Op::EndsWith, [Value::Text(a), Value::Text(b)]) => Truth(a.ends_with(b.as_str())),
            (Op::Contains, [Value::Text(a), Value::Text(b)]) => Truth(a.contains(b.as_str())),
            (Op::StartsWith | Op::EndsWith, [Value::Seq(t, a), Value::Seq(u, b)]) if t == u => {
                if b.len() > a.len() {
                    Truth(false)
                } else {
                    let mut all = true;
                    let from = match op {
                        Op::EndsWith => a.len() - b.len(),
                        _ => 0,
                    };
                    for (x, y) in a[from..].iter().zip(b) {
                        match same(x, y) {
                            Ok(true) => {}
                            Ok(false) => {
                                all = false;
                                break;
                            }
                            Err(g) => return Err(Fault::Op(Undefined::Unknown(g))),
                        }
                    }
                    Truth(all)
                }
            }
            (Op::Decoded, [v @ Value::Seq(..)]) => v.clone(),
            // A text's letters: its graphemes, by Unicode's rules (UAX
            // #29, `UNICODE` its version; the user's go, 2026-12-19).
            (Op::Decoded, [Value::Text(s)]) => {
                use unicode_segmentation::UnicodeSegmentation;
                Value::Seq(Type::Char, s.graphemes(true).map(|g| Value::Char(g.to_string())).collect())
            }
            (Op::Less, [Value::Text(a), Value::Text(b)] | [Value::Char(a), Value::Char(b)]) => {
                Truth(a.as_bytes() < b.as_bytes())
            }
            (Op::AtMost, [Value::Text(a), Value::Text(b)] | [Value::Char(a), Value::Char(b)]) => {
                Truth(a.as_bytes() <= b.as_bytes())
            }
            (Op::Index, [Value::Seq(_, holds), Int(i)]) => {
                match usize::try_from(i).ok().and_then(|k| holds.get(k)) {
                    Some(v) => v.clone(),
                    None => {
                        return Err(Fault::Op(Undefined::Index(format!(
                            "the index is {i}, and the sequence holds {}",
                            holds.len()
                        ))))
                    }
                }
            }
            (Op::Field(name), [Value::Record(r, values)]) => {
                match r.field(name).and_then(|(place, _)| values.get(place)) {
                    Some(v) => v.clone(),
                    None => return Err(Fault::Stuck),
                }
            }
            // `#a`: nothing of it is known but its name.
            (Op::Field(name), [Value::Named(_, n)]) => {
                return Err(Fault::Op(Undefined::Unknown(format!("#{n}.{name}"))))
            }
            (Op::Field(name), [Value::Partial(r, values)]) => {
                match r.field(name).and_then(|(place, _)| values.get(place)) {
                    Some(Some(v)) => v.clone(),
                    Some(None) => {
                        return Err(Fault::Op(Undefined::Unknown(format!("{}::{name}", r.name))))
                    }
                    None => return Err(Fault::Stuck),
                }
            }
            _ => return Err(Fault::Stuck),
        })
    }
}

/// An operation on machine integers, as Rust's debug build gives it:
/// past the type's range, no value (`Undefined::Overflow`). `None` for
/// any other operation.
    #[inline(never)]
fn fixed_op(op: &Op, args: &[Value], how: Arithmetic) -> Option<Exactly> {
    use Value::{Fixed, Truth};
    let past = |m: &Machine, what: String| {
        Err(Fault::Op(Undefined::Overflow(format!(
            "{what} is past `{}`, which holds {} to {}",
            m.name(),
            m.lowest(),
            m.highest()
        ))))
    };
    // A literal past its type is a mistake whatever the setting, as in
    // Rust (`300u8` does not compile).
    let literal = |m: &Machine, n: BigInt| match m.holds(&n) {
        true => Ok(Fixed(*m, n)),
        false => past(m, n.to_string()),
    };
    let within = |m: &Machine, n: BigInt, what: String| match how.kept(m, n) {
        Some(n) => Ok(Fixed(*m, n)),
        None => past(m, what),
    };
    Some(match (op, args) {
        (Op::Fixed(m, n), []) => literal(m, n.clone()),
        (Op::Add, [Fixed(m, a), Fixed(k, b)]) if m == k => within(m, a + b, format!("{a} + {b}")),
        (Op::Sub, [Fixed(m, a), Fixed(k, b)]) if m == k => within(m, a - b, format!("{a} - {b}")),
        (Op::Mul, [Fixed(m, a), Fixed(k, b)]) if m == k => within(m, a * b, format!("{a} * {b}")),
        (Op::Div | Op::Rem, [Fixed(m, _), Fixed(k, b)]) if m == k && b.is_zero() => {
            Err(Fault::Op(Undefined::DivisionByZero))
        }
        // `i64::MIN / -1` and `i64::MIN % -1` overflow in Rust; wrapped
        // or clamped, the remainder is 0 (`wrapping_rem`).
        (Op::Div, [Fixed(m, a), Fixed(k, b)]) if m == k => within(m, how.divide(a, b).0, format!("{a} / {b}")),
        (Op::Rem, [Fixed(m, a), Fixed(k, b)]) if m == k => {
            let (q, r) = how.divide(a, b);
            match how.kept(m, q) {
                Some(_) => Ok(Fixed(*m, r)),
                None => past(m, format!("{a} % {b}")),
            }
        }
        (Op::Less, [Fixed(m, a), Fixed(k, b)]) if m == k => Ok(Truth(a < b)),
        (Op::AtMost, [Fixed(m, a), Fixed(k, b)]) if m == k => Ok(Truth(a <= b)),
        (Op::Within, [Fixed(m, a), Fixed(k, b), Fixed(j, t)]) if m == k && k == j => {
            Ok(Truth((a - b).abs() <= *t))
        }
        (Op::Widen(None), [Fixed(_, n)]) => Ok(Value::Int(n.clone())),
        (Op::Widen(Some(m)), [Fixed(from, n)]) if m.widens(*from) => Ok(Fixed(*m, n.clone())),
        // Past its range whatever the model's overflow: `narrow` says
        // the value fits.
        (Op::Narrow(m), [Value::Int(n)]) => literal(m, n.clone()),
        (Op::As(None), [Value::Int(n) | Fixed(_, n)]) => Ok(Value::Int(n.clone())),
        (Op::As(Some(m)), [Value::Int(n) | Fixed(_, n)]) => literal(m, n.clone()),
        _ => return None,
    })
}

impl Exact {
    /// `calls(f)`: the calls of the run read to `f`, each a record
    /// `(at, ended, takes, gives)`. No value where the run's calls are not kept.
    #[inline(never)]
    fn calls_of(&self, f: &str) -> Exactly {
        if !self.log.keeps() {
            return Err(Fault::Op(Undefined::Unknown("the calls of a run".to_string())));
        }
        let callee = self.calls.get(f).ok_or(Fault::Stuck)?;
        let Some(Type::Seq(t)) = calls_type(callee) else {
            return Err(Fault::Stuck);
        };
        let Type::Record(r) = &*t else {
            return Err(Fault::Stuck);
        };
        let trace = self.log.trace();
        no_value_in(&trace)?;
        let mut holds = Vec::new();
        for (at, c) in trace.into_iter().enumerate() {
            if c.made.0 != f {
                continue;
            }
            let Some(gave) = c.gave else {
                return Err(Fault::Op(Undefined::Unknown(format!("what `{f}` gave, still under way"))));
            };
            let Some((_, Type::Record(takes))) = r.fields.get(2) else {
                return Err(Fault::Stuck);
            };
            let ended = c.ended.unwrap_or(at + 1);
            let values = vec![
                Value::Int(BigInt::from(at)),
                Value::Int(BigInt::from(ended)),
                Value::Record(takes.clone(), c.made.1),
                gave,
            ];
            holds.push(Value::Record(r.clone(), values));
        }
        Ok(Value::Seq((*t).clone(), holds))
    }

    /// Whether `v` fits the pattern `pat` of a route: each name bound in
    /// `env`, or equal to what it is bound to there; `value` gives the
    /// values compared with.
    fn fits(&self, pat: &Pat, v: &Value, value: &dyn Fn(usize) -> Exactly, env: &mut BTreeMap<String, Value>) -> Result<bool, Fault<Undefined>> {
        let (holds, pats) = match pat {
            Pat::Any => return Ok(true),
            Pat::Is(k) => return equal(&self.run, v, &value(*k)?),
            Pat::Bind(n) => {
                if let Some(w) = env.get(n) {
                    return equal(&self.run, v, w);
                }
                env.insert(n.clone(), v.clone());
                return Ok(true);
            }
            Pat::Variant(_, i, pats) => match self.run.resolve(v)? {
                Value::Variant(_, j, _) if j != *i => return Ok(false),
                Value::Variant(_, _, holds) => (holds, pats),
                _ => return Err(Fault::Stuck),
            },
            Pat::Fields(_, pats) => match self.run.resolve(v)? {
                Value::Record(_, holds) => (holds, pats),
                _ => return Err(Fault::Stuck),
            },
        };
        for (p, v) in pats.iter().zip(&holds) {
            if !self.fits(p, v, value, env)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// A route short form over the calls of the run read.
    #[inline(never)]
    fn route(
        &self,
        r: &Route,
        args: &[Exactly],
        mut cond: Option<&mut dyn FnMut(&[Exactly]) -> Exactly>,
    ) -> Exactly {
        if !self.log.keeps() {
            return Err(Fault::Op(Undefined::Unknown("the calls of a run".to_string())));
        }
        let value = |k: usize| -> Exactly { args.get(k).cloned().unwrap_or(Err(Fault::Stuck)) };
        let trace = self.log.trace();
        no_value_in(&trace)?;
        let binders = r.binders();
        // Whether call `c` matches `p`, given and binding names in `env`.
        let matches = |p: &CallPattern, c: &Logged, env: &mut BTreeMap<String, Value>| -> Result<bool, Fault<Undefined>> {
            if c.made.0 != p.f || c.made.1.len() != p.args.len() {
                return Ok(false);
            }
            let Some(gave) = &c.gave else {
                return Err(Fault::Op(Undefined::Unknown(format!("what `{}` gave, still under way", p.f))));
            };
            let pats = p.args.iter().zip(&c.made.1).chain(p.gives.iter().map(|g| (g, gave)));
            for (pat, v) in pats {
                if !self.fits(pat, v, &value, env)? {
                    return Ok(false);
                }
            }
            Ok(true)
        };
        match r.kind {
            RouteKind::Count(compare) => {
                let n = match self.run.resolve(&value(0)?)? {
                    Value::Int(n) => n,
                    _ => return Err(Fault::Stuck),
                };
                let mut count = BigInt::from(0);
                for c in &trace {
                    if matches(&r.call, c, &mut BTreeMap::new())? {
                        count += 1;
                    }
                }
                Ok(Value::Truth(match compare {
                    Compare::Exactly => count == n,
                    Compare::AtLeast => count >= n,
                    Compare::AtMost => count <= n,
                }))
            }
            RouteKind::Always => {
                for c in &trace {
                    let mut env = BTreeMap::new();
                    if !matches(&r.call, c, &mut env)? {
                        continue;
                    }
                    let given: Vec<Exactly> = binders.iter().map(|n| env.get(n).cloned().ok_or(Fault::Stuck)).collect();
                    let holds = match (&mut cond, binders.is_empty()) {
                        (Some(cond), false) => cond(&given),
                        _ => value(r.arity() - 1),
                    };
                    if !decides(&self.run, &holds)? {
                        return Ok(Value::Truth(false));
                    }
                }
                Ok(Value::Truth(true))
            }
            RouteKind::After => {
                let Some(first) = &r.after else {
                    return Err(Fault::Stuck);
                };
                for (i, c) in trace.iter().enumerate() {
                    let mut env = BTreeMap::new();
                    if !matches(&r.call, c, &mut env)? {
                        continue;
                    }
                    let mut found = false;
                    for d in &trace[..i] {
                        if matches(first, d, &mut env.clone())? {
                            found = true;
                            break;
                        }
                    }
                    if !found {
                        return Ok(Value::Truth(false));
                    }
                }
                Ok(Value::Truth(true))
            }
        }
    }
}

impl Exact {
    /// A route form of a row's row, its values as written, over the
    /// calls of the run this reading kept.
    pub fn row_route(&self, r: &Route, values: &[Value]) -> Exactly {
        let args: Vec<Exactly> = values.iter().cloned().map(Ok).collect();
        self.route(r, &args, None)
    }
}

/// Why a reading has no value, in words.
pub fn fault_said(e: &Fault<Undefined>) -> String {
    match e {
        Fault::Op(
            Undefined::Overflow(why) | Undefined::Ambiguous(why) | Undefined::Index(why) | Undefined::Outside(why),
        ) => why.clone(),
        Fault::Op(Undefined::DivisionByZero) => "a division by zero".to_string(),
        Fault::Op(Undefined::Unknown(g)) => format!("no value for {g}"),
        Fault::Op(Undefined::Budget(why)) => why.clone(),
        Fault::Stuck => "it cannot be read here".to_string(),
        Fault::Op(u) => format!("{u:?}"),
    }
}

/// A run one of whose calls had no value has none: what its calls were
/// is not read (dry run, choice S4).
fn no_value_in(trace: &[Logged]) -> Result<(), Fault<Undefined>> {
    match trace.iter().find(|c| c.gave.is_none()) {
        Some(c) => Err(Fault::Op(Undefined::Unknown(c.made.0.clone()))),
        None => Ok(()),
    }
}

/// Whether two values are one, each known all through first.
fn equal(h: &crate::symbolic::Handle, a: &Value, b: &Value) -> Result<bool, Fault<Undefined>> {
    let (a, b) = (h.deep(a)?, h.deep(b)?);
    same(&a, &b).map_err(|g| Fault::Op(Undefined::Unknown(g)))
}

/// `(lo..hi).all(|x| p)`: `p` at each number in turn, until one is not
/// true.
#[inline(never)]
fn all_exactly(
    h: &crate::symbolic::Handle,
    lo: &Exactly,
    hi: &Exactly,
    run: &mut dyn FnMut(usize, &[Exactly]) -> Exactly,
) -> Exactly {
    let (Value::Int(mut x), Value::Int(hi)) = (lo.clone()?, hi.clone()?) else {
        return Err(Fault::Stuck);
    };
    while x < hi {
        if !decides(h, &run(2, &[Ok(Value::Int(x.clone()))]))? {
            return Ok(Value::Truth(false));
        }
        x += 1;
    }
    Ok(Value::Truth(true))
}

/// Bounds a value lies in, and whether computing it may have no value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub span: Span,
    pub may_fault: bool,
}

/// The numbers a span holds: `/` rounds on one and not the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Numbers {
    Int,
    Real,
    /// A machine integer: whole, and in its type's range.
    Fixed(Machine),
}

impl Numbers {
    /// Whole numbers: `/` rounds toward zero.
    pub fn whole(self) -> bool {
        !matches!(self, Numbers::Real)
    }
}

/// Bounds of an operation on machine integers: its span with each end
/// in the type's range. Past it: a fault (an overflow) where the model
/// fails; the ends clamped where it clamps; where it wraps, the span
/// taken around when both ends go around as many times, else the whole
/// range. Any other bounds as they are.
fn kept_in(of: Numbers, b: Bounded, how: Arithmetic) -> Bounded {
    let Numbers::Fixed(m) = of else { return b };
    let b = b?;
    let Span::Number(_, low, high) = &b.span else {
        return Ok(b);
    };
    let (lo, hi) = (Rational::integer(m.lowest()), Rational::integer(m.highest()));
    let below = low.as_ref().is_none_or(|l| *l < lo);
    let above = high.as_ref().is_none_or(|h| *h > hi);
    let span = |low: Rational, high: Rational, may_fault: bool| {
        Ok(Bounds {
            span: Span::Number(of, Some(low), Some(high)),
            may_fault,
        })
    };
    match how.overflow {
        Overflow::Fail => {
            let low = low.clone().map_or(lo.clone(), |l| l.max(lo.clone()));
            let high = high.clone().map_or(hi.clone(), |h| h.min(hi.clone()));
            if low > high {
                return Err(Fault::Op(Undefined::Overflow(format!("every value is past `{}`", m.name()))));
            }
            span(low, high, b.may_fault || below || above)
        }
        Overflow::Clamp => {
            let keep = |e: Rational| e.max(lo.clone()).min(hi.clone());
            span(low.clone().map_or(lo.clone(), keep), high.clone().map_or(hi.clone(), keep), b.may_fault)
        }
        Overflow::Wrap if !below && !above => {
            span(low.clone().unwrap_or(lo), high.clone().unwrap_or(hi), b.may_fault)
        }
        Overflow::Wrap => {
            let turn = |e: &Option<Rational>| {
                let n = e.as_ref()?.to_integer()?;
                let size = BigInt::from(1) << m.bits;
                let floor = Arithmetic { division: Division::Floor, ..Arithmetic::default() };
                Some((floor.divide(&(&n - m.lowest()), &size).0, how.kept(&m, n)?))
            };
            match (turn(low), turn(high)) {
                (Some((t, l)), Some((u, h))) if t == u => {
                    span(Rational::integer(l), Rational::integer(h), b.may_fault)
                }
                _ => span(lo, hi, b.may_fault),
            }
        }
    }
}

/// Where a value lies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Span {
    /// The truths it may be: at least one.
    Truth { yes: bool, no: bool },
    /// A number of one type from the low end to the high end, both in.
    /// An end that is `None` is no end: the number may be as low, or as
    /// high, as its type goes. For an `Int`, each end is whole.
    Number(Numbers, Option<Rational>, Option<Rational>),
    /// A record, each field in its span.
    Record(Record, Vec<Span>),
    /// An enum: for each variant, `None` when it may not be, else the
    /// spans of what it holds. At least one may be.
    Variant(Enum, Vec<Option<Vec<Span>>>),
    /// A sequence of values of this type: its length, a span of `Int`
    /// from zero up; a span every value it holds lies in; and the spans
    /// of its first places, each surely held (no more of them than its
    /// least length), so that a sequence known at a point is known
    /// exactly.
    Seq(Type, Box<Span>, Box<Span>, Vec<Span>),
    /// Text: the span of its length in bytes, and the text itself when
    /// it is known.
    Text(Box<Span>, Option<String>),
    /// A byte, when it is known.
    Byte(Option<u8>),
    /// A char, when it is known.
    Char(Option<String>),
    /// The fields a record with `..` does not state: any, never equal
    /// or different surely.
    Rest,
}

/// A loop by bounds: any value of what it carries, perhaps none.
#[inline(never)]
fn loop_bounds(xs: Option<&Bounded>, start: &Bounded) -> Bounded {
    if let Some(xs) = xs {
        let xs = xs.clone()?;
        // Over a sequence surely empty, a fold gives what it starts from.
        if let Span::Seq(_, length, _, _) | Span::Text(length, _) = &xs.span {
            if one_length(length) == Some(0) {
                return start.clone();
            }
        }
    }
    let start = start.clone()?;
    Ok(Bounds {
        may_fault: true,
        ..Bounds::any(&type_of(&start.span))
    })
}

/// The type of the values a span holds.
fn type_of(span: &Span) -> Type {
    match span {
        Span::Truth { .. } => Type::Truth,
        Span::Number(Numbers::Int, ..) => Type::Int,
        Span::Number(Numbers::Real, ..) => Type::Real,
        Span::Number(Numbers::Fixed(m), ..) => Type::Machine(*m),
        Span::Record(r, _) => Type::Record(r.clone()),
        Span::Variant(e, _) => Type::Enum(e.clone()),
        Span::Seq(t, ..) => Type::Seq(Box::new(t.clone())),
        Span::Text(..) => Type::Encoded(Box::new(Type::Char)),
        Span::Byte(_) => Type::Byte,
        Span::Char(_) => Type::Char,
        Span::Rest => crate::model::rest_type(),
    }
}

/// γ: `value` lies in `span`.
pub fn lies_in(value: &Value, span: &Span) -> bool {
    match (value, span) {
        (Value::Truth(b), Span::Truth { yes, no }) => match b {
            true => *yes,
            false => *no,
        },
        (Value::Int(n), Span::Number(Numbers::Int, low, high)) => {
            inside(&Rational::integer(n.clone()), low, high)
        }
        (Value::Real(q), Span::Number(Numbers::Real, low, high)) => inside(q, low, high),
        (Value::Fixed(m, n), Span::Number(Numbers::Fixed(k), low, high)) => {
            m == k && inside(&Rational::integer(n.clone()), low, high)
        }
        (Value::Record(r, values), Span::Record(s, spans)) => {
            r == s
                && values.len() == spans.len()
                && values.iter().zip(spans).all(|(v, s)| lies_in(v, s))
        }
        (Value::Partial(r, values), Span::Record(s, spans)) => {
            r == s
                && values.len() == spans.len()
                && values
                    .iter()
                    .zip(spans)
                    .all(|(v, s)| v.as_ref().is_none_or(|v| lies_in(v, s)))
        }
        // Any tree where a tree holds itself.
        (Value::Variant(e, _, _), Span::Variant(f, _)) if f.cut() => e == f,
        (Value::Variant(e, i, holds), Span::Variant(f, may)) => {
            e == f
                && may.get(*i).is_some_and(|m| {
                    m.as_ref().is_some_and(|spans| {
                        spans.len() == holds.len()
                            && holds.iter().zip(spans).all(|(v, s)| lies_in(v, s))
                    })
                })
        }
        (Value::Text(s), Span::Text(length, known)) => {
            lies_in(&Value::Int(BigInt::from(s.len())), length)
                && known.as_ref().is_none_or(|k| k == s)
        }
        (Value::Byte(b), Span::Byte(known)) => known.is_none_or(|k| k == *b),
        (Value::Char(c), Span::Char(known)) => known.as_ref().is_none_or(|k| k == c),
        (Value::Seq(t, holds), Span::Seq(u, length, each, first)) => {
            t == u
                && lies_in(&Value::Int(BigInt::from(holds.len())), length)
                && holds.iter().all(|v| lies_in(v, each))
                && first.len() <= holds.len()
                && holds.iter().zip(first).all(|(v, s)| lies_in(v, s))
        }
        _ => false,
    }
}

/// γ on outcomes of type `of`: what `exact` gave is one of those
/// `bounds` stand for. A value must be of the type and lie in the span;
/// a fault is allowed where the bounds may fault, or are a fault.
pub fn covers(of: &Type, bounds: &Outcome<Bounds, Undefined>, exact: &Exactly) -> bool {
    match (bounds, exact) {
        // Bounds read past a budget say nothing, and claim nothing.
        (Err(Fault::Op(Undefined::Budget(_))), _) => true,
        (Err(Fault::Op(_)), Err(Fault::Op(_))) => true,
        // A value of the world `Exact` does not know: any bounds hold it.
        (Ok(_), Err(Fault::Op(Undefined::Unknown(_)))) => true,
        (Ok(b), Err(Fault::Op(_))) => b.may_fault,
        (Ok(b), Ok(v)) => Exact::default().has_type(v, of) && lies_in(v, &b.span),
        _ => false,
    }
}

impl Bounds {
    /// Exactly `value`.
    pub fn exactly(value: &Value) -> Bounds {
        fn span(v: &Value) -> Span {
            match v {
                Value::Fn(_) => Span::Rest,
                Value::Truth(b) => Span::Truth { yes: *b, no: !*b },
                Value::Int(n) => point(Numbers::Int, Rational::integer(n.clone())),
                Value::Real(q) => point(Numbers::Real, q.clone()),
                Value::Fixed(m, n) => point(Numbers::Fixed(*m), Rational::integer(n.clone())),
                // Never read by bounds: a symbolic run reads it exactly.
                Value::Unknown(_) => Span::Rest,
                Value::Record(r, values) => {
                    Span::Record(r.clone(), values.iter().map(span).collect())
                }
                Value::Variant(e, i, holds) => Span::Variant(
                    e.clone(),
                    (0..e.variants.len())
                        .map(|k| (k == *i).then(|| holds.iter().map(span).collect()))
                        .collect(),
                ),
                Value::Text(s) => Span::Text(
                    Box::new(point(
                        Numbers::Int,
                        Rational::integer(BigInt::from(s.len())),
                    )),
                    Some(s.clone()),
                ),
                Value::Byte(b) => Span::Byte(Some(*b)),
                Value::Char(c) => Span::Char(Some(c.clone())),
                Value::Seq(t, holds) => held(t, holds.iter().map(span).collect())
                    .unwrap_or_else(|| Bounds::any(&Type::Seq(Box::new(t.clone()))).span),
                Value::Any(t) | Value::Named(t, _) => Bounds::any(t).span,
                // A field not known: any value of its type.
                Value::Partial(r, values) => Span::Record(
                    r.clone(),
                    values
                        .iter()
                        .zip(&r.fields)
                        .map(|(v, (_, t))| match v {
                            Some(v) => span(v),
                            None => Bounds::any(t).span,
                        })
                        .collect(),
                ),
            }
        }
        Bounds {
            span: span(value),
            may_fault: false,
        }
    }
    /// Any value of the type.
    pub fn any(of: &Type) -> Bounds {
        fn span(t: &Type) -> Span {
            match t {
                Type::Fn(..) => Span::Rest,
                Type::Truth => Span::Truth {
                    yes: true,
                    no: true,
                },
                // No value is of a parameter: its span is never read.
                Type::Int => Span::Number(Numbers::Int, None, None),
                Type::Real | Type::Param { .. } => Span::Number(Numbers::Real, None, None),
                // Bounded: the machine type's own range (choice S7).
                Type::Machine(m) => Span::Number(
                    Numbers::Fixed(*m),
                    Some(Rational::integer(m.lowest())),
                    Some(Rational::integer(m.highest())),
                ),
                Type::Record(r) if r.name == crate::model::REST => Span::Rest,
                Type::Record(r) => {
                    Span::Record(r.clone(), r.fields.iter().map(|(_, f)| span(f)).collect())
                }
                Type::Enum(e) => Span::Variant(
                    e.clone(),
                    e.variants
                        .iter()
                        .map(|(_, ts)| Some(ts.iter().map(span).collect()))
                        .collect(),
                ),
                Type::Seq(t) => Span::Seq(
                    (**t).clone(),
                    Box::new(Span::Number(Numbers::Int, Some(Rational::integer(0)), None)),
                    Box::new(span(t)),
                    vec![],
                ),
                Type::Encoded(_) => Span::Text(
                    Box::new(Span::Number(Numbers::Int, Some(Rational::integer(0)), None)),
                    None,
                ),
                Type::Byte => Span::Byte(None),
                Type::Char => Span::Char(None),
            }
        }
        Bounds {
            span: span(of),
            may_fault: false,
        }
    }
    /// A number from `low` to `high`. `None` when `low` is above `high`.
    pub fn between(of: Numbers, low: Rational, high: Rational) -> Option<Bounds> {
        (low <= high).then_some(Bounds {
            span: Span::Number(of, Some(low), Some(high)),
            may_fault: false,
        })
    }
    /// The truth every exact value is, when they are all one, with no
    /// fault.
    pub fn surely(&self) -> Option<bool> {
        match (&self.span, self.may_fault) {
            (Span::Truth { yes, no }, false) if yes != no => Some(*yes),
            _ => None,
        }
    }
}

fn point(of: Numbers, q: Rational) -> Span {
    Span::Number(of, Some(q.clone()), Some(q))
}

/// `q` is from `low` to `high`, a missing end no end.
fn inside(q: &Rational, low: &Option<Rational>, high: &Option<Rational>) -> bool {
    low.as_ref().is_none_or(|l| l <= q) && high.as_ref().is_none_or(|h| q <= h)
}

/// An end of a range, or past every number on one side.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum End {
    Below,
    At(Rational),
    Above,
}

impl End {
    fn low(e: &Option<Rational>) -> End {
        e.clone().map_or(End::Below, End::At)
    }
    fn high(e: &Option<Rational>) -> End {
        e.clone().map_or(End::Above, End::At)
    }
    /// The end as a span keeps it: no end when past every number.
    fn finite(self) -> Option<Rational> {
        match self {
            End::At(q) => Some(q),
            _ => None,
        }
    }
    fn sign(&self) -> std::cmp::Ordering {
        match self {
            End::Below => std::cmp::Ordering::Less,
            End::At(q) => q.cmp(&Rational::integer(0)),
            End::Above => std::cmp::Ordering::Greater,
        }
    }
    /// The product of two ends: zero times no end is zero, as every
    /// number of a range is finite.
    fn times(&self, other: &End) -> End {
        use std::cmp::Ordering::{Equal, Greater, Less};
        match (self, other) {
            (End::At(a), End::At(b)) => End::At(a.times(b)),
            _ => match (self.sign(), other.sign()) {
                (Equal, _) | (_, Equal) => End::At(Rational::integer(0)),
                (Greater, Greater) | (Less, Less) => End::Above,
                _ => End::Below,
            },
        }
    }
    fn abs(&self) -> End {
        match self {
            End::At(q) => End::At(q.abs()),
            _ => End::Above,
        }
    }
}

/// `span` is right for a value of type `of`.
fn fits(span: &Span, of: &Type) -> bool {
    match (span, of) {
        (Span::Truth { yes, no }, Type::Truth) => *yes || *no,
        (Span::Number(Numbers::Fixed(m), low, high), Type::Machine(k)) => {
            let lo = Rational::integer(m.lowest());
            let hi = Rational::integer(m.highest());
            m == k
                && low.as_ref().is_some_and(|l| l.is_integer() && *l >= lo)
                && high.as_ref().is_some_and(|h| h.is_integer() && *h <= hi)
                && End::low(low) <= End::high(high)
        }
        (Span::Number(numbers, low, high), Type::Int | Type::Real) => {
            let whole = |e: &Option<Rational>| e.as_ref().is_none_or(|q| q.is_integer());
            End::low(low) <= End::high(high)
                && match numbers {
                    Numbers::Int => of == &Type::Int && whole(low) && whole(high),
                    Numbers::Real => of == &Type::Real,
                    Numbers::Fixed(_) => false,
                }
        }
        (Span::Record(r, spans), Type::Record(t)) => r == t && fits_fields(spans, t, fits),
        (Span::Variant(e, _), Type::Enum(t)) if e.cut() => e == t,
        (Span::Variant(e, may), Type::Enum(t)) => {
            let t = if t.cut() { e } else { t };
            e == t
                && may.len() == t.variants.len()
                && may.iter().any(Option::is_some)
                && may.iter().zip(&t.variants).all(|(m, (_, ts))| {
                    m.as_ref().is_none_or(|spans| {
                        spans.len() == ts.len() && spans.iter().zip(ts).all(|(s, t)| fits(s, t))
                    })
                })
        }
        (Span::Text(length, known), Type::Encoded(c)) => {
            **c == Type::Char
                && fits(length, &Type::Int)
                && matches!(&**length, Span::Number(_, Some(low), _) if low >= &Rational::integer(0))
                && known
                    .as_ref()
                    .is_none_or(|k| lies_in(&Value::Int(BigInt::from(k.len())), length))
        }
        (Span::Byte(_), Type::Byte) | (Span::Char(_), Type::Char) => true,
        // What an opaque record holds, not said (`agree::veiled`): a
        // variant or a record that holds one is made of it as of any
        // record, `R::Good(t)`.
        (Span::Rest, Type::Record(_)) => true,
        (Span::Seq(t, length, each, first), Type::Seq(u)) => {
            t == &**u
                && fits(length, &Type::Int)
                && matches!(&**length, Span::Number(_, Some(low), _)
                    if low >= &Rational::integer(0) && low >= &Rational::integer(BigInt::from(first.len())))
                && fits(each, t)
                && first.iter().all(|s| fits(s, t))
        }
        _ => false,
    }
}

/// The reading by bounds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ranges {
    pub calls: Arc<Calls>,
}

impl Ranges {
    /// A call of `f` on these bounds: its body run on them, or else any
    /// value of its type, which may be none; none at all when its type
    /// names a parameter. It may fault where an argument may.
    fn call(&self, f: &str, args: &[Bounds]) -> Bounded {
        let callee = self.calls.get(f).ok_or(Fault::Stuck)?;
        if args.len() != callee.takes.len() {
            return Err(Fault::Stuck);
        }
        // What it takes, cut to its ranges: outside, no value.
        let mut outside = false;
        let mut cut = Vec::with_capacity(args.len());
        for ((n, _), b) in callee.takes.iter().zip(args) {
            match callee.ranges.takes.get(n) {
                Some(range) => match range.cut(b) {
                    Some((b, out)) => {
                        outside |= out;
                        cut.push(b);
                    }
                    None => {
                        return Err(Fault::Op(Undefined::Outside(format!(
                            "`{f}` takes `{n}` in {range}, given none of it"
                        ))))
                    }
                },
                None => cut.push(b.clone()),
            }
        }
        let args = cut.as_slice();
        let gives = match &callee.body {
            Some(body) => {
                let memo = &self.calls.memo.ranges;
                let known = memo
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(f)
                    .and_then(|seen| {
                        seen.iter()
                            .find(|(at, _)| at.as_slice() == args)
                            .map(|(_, g)| g.clone())
                    });
                let reading = || {
                    self.calls
                        .memo
                        .reading
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                };
                let again = reading()
                    .iter()
                    .any(|(g, at)| g == f && at.as_slice() == args);
                match known {
                    Some(gives) => gives,
                    None if again => Ok(Bounds {
                        may_fault: true,
                        ..Bounds::any(&callee.gives)
                    }),
                    None => {
                        let active = self.calls.enter(f)?;
                        reading().push((f.to_string(), args.to_vec()));
                        let names = callee.takes.iter().map(|(n, _)| n.clone());
                        let gives = eval(self, &names.zip(args.iter().cloned()).collect(), body);
                        reading().pop();
                        drop(active);
                        if !matches!(gives, Err(Fault::Op(Undefined::Budget(_)))) {
                            memo.lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .entry(f.to_string())
                                .or_default()
                                .push((args.to_vec(), gives.clone()));
                        }
                        gives
                    }
                }
            }
            None if callee.gives.open() => Err(Fault::Op(Undefined::Unknown(f.to_string()))),
            // The world gives a value: not knowing it is no fault.
            None => Ok(self.promised(f, callee, args)),
        };
        // What it gives, cut to its range: by its body, outside is no
        // value; the world's value is in it (check and evidence say so).
        let gives = match (gives, &callee.ranges.gives) {
            (Ok(b), Some((_, range))) => match range.cut(&b) {
                Some((cut, out)) => Ok(Bounds {
                    may_fault: cut.may_fault || (out && callee.body.is_some()),
                    ..cut
                }),
                None if callee.body.is_some() => Err(Fault::Op(Undefined::Outside(format!(
                    "`{f}` gives in {range}, and its body gives none of it"
                )))),
                None => Ok(range.bounds().unwrap_or(b)),
            },
            (gives, _) => gives,
        };
        let may_fault = outside || args.iter().any(|b| b.may_fault);
        gives.map(|b| Bounds {
            may_fault: b.may_fault || may_fault,
            ..b
        })
    }
}

type Bounded = Outcome<Bounds, Undefined>;

/// The smallest span holding both. `None` for two of different kinds.
fn hull(a: &Span, b: &Span) -> Option<Span> {
    Some(match (a, b) {
        (Span::Truth { yes: a, no: b }, Span::Truth { yes: c, no: d }) => Span::Truth {
            yes: *a || *c,
            no: *b || *d,
        },
        (Span::Number(a, al, ah), Span::Number(b, bl, bh)) if a == b => Span::Number(
            *a,
            End::low(al).min(End::low(bl)).finite(),
            End::high(ah).max(End::high(bh)).finite(),
        ),
        (Span::Record(r, xs), Span::Record(s, ys)) if r == s && xs.len() == ys.len() => {
            let fields = xs.iter().zip(ys).map(|(x, y)| hull(x, y));
            Span::Record(r.clone(), fields.collect::<Option<_>>()?)
        }
        // Any tree, joined with a tree, is any tree.
        (Span::Variant(e, _), Span::Variant(f, _)) if e == f && (e.cut() || f.cut()) => {
            Span::Variant(if e.cut() { e.clone() } else { f.clone() }, vec![])
        }
        (Span::Variant(e, xs), Span::Variant(f, ys)) if e == f && xs.len() == ys.len() => {
            let mut may = Vec::with_capacity(xs.len());
            for (x, y) in xs.iter().zip(ys) {
                may.push(match (x, y) {
                    (None, None) => None,
                    (Some(x), None) | (None, Some(x)) => Some(x.clone()),
                    (Some(x), Some(y)) if x.len() == y.len() => Some(
                        x.iter()
                            .zip(y)
                            .map(|(a, b)| hull(a, b))
                            .collect::<Option<_>>()?,
                    ),
                    _ => return None,
                });
            }
            Span::Variant(e.clone(), may)
        }
        (Span::Text(al, a), Span::Text(bl, b)) => {
            Span::Text(Box::new(hull(al, bl)?), a.clone().filter(|_| a == b))
        }
        (Span::Byte(a), Span::Byte(b)) => Span::Byte(a.filter(|_| a == b)),
        (Span::Char(a), Span::Char(b)) => Span::Char(a.clone().filter(|_| a == b)),
        (Span::Rest, Span::Rest) => Span::Rest,
        // The first places both surely hold, each joined.
        (Span::Seq(t, al, ae, af), Span::Seq(u, bl, be, bf)) if t == u => Span::Seq(
            t.clone(),
            Box::new(hull(al, bl)?),
            Box::new(hull(ae, be)?),
            af.iter()
                .zip(bf)
                .map(|(a, b)| hull(a, b))
                .collect::<Option<_>>()?,
        ),
        _ => return None,
    })
}

/// What either may give.
fn join(a: Bounded, b: Bounded) -> Bounded {
    match (a, b) {
        (Err(Fault::Stuck), _) | (_, Err(Fault::Stuck)) => Err(Fault::Stuck),
        // A side read past its budget tells nothing of what it gives:
        // said, not taken for a fault (finding 24).
        (Err(Fault::Op(Undefined::Budget(why))), _)
        | (_, Err(Fault::Op(Undefined::Budget(why)))) => Err(Fault::Op(Undefined::Budget(why))),
        (Err(fault), Err(_)) => Err(fault),
        (Err(_), Ok(b)) | (Ok(b), Err(_)) => Ok(Bounds {
            may_fault: true,
            ..b
        }),
        (Ok(a), Ok(b)) => match hull(&a.span, &b.span) {
            Some(span) => Ok(Bounds {
                span,
                may_fault: a.may_fault || b.may_fault,
            }),
            None => Err(Fault::Stuck),
        },
    }
}

/// What a `match` on `scrutinee` may give: what the arm of each variant
/// it may be gives, joined, and a fault if it may fault.
fn arms(
    whole: &Enum,
    scrutinee: &Bounded,
    arm: &mut dyn FnMut(usize, &[Span]) -> Bounded,
) -> Bounded {
    let (may, may_fault) = match scrutinee {
        // Any tree where a tree holds itself: any variant of the enum the
        // `match` reads.
        Ok(Bounds {
            span: Span::Variant(e, _),
            may_fault,
        }) if e.cut() => match Bounds::any(&Type::Enum(whole.clone())).span {
            Span::Variant(_, may) => (may, *may_fault),
            _ => return Err(Fault::Stuck),
        },
        Ok(Bounds {
            span: Span::Variant(_, may),
            may_fault,
        }) => (may.clone(), *may_fault),
        Ok(_) => return Err(Fault::Stuck),
        Err(fault) => return Err(fault.clone()),
    };
    let mut gives: Option<Bounded> = None;
    for (k, holds) in may.iter().enumerate() {
        if let Some(holds) = holds {
            let this = arm(k, holds);
            gives = Some(match gives {
                None => this,
                Some(before) => join(before, this),
            });
        }
    }
    match gives {
        None => Err(Fault::Stuck),
        Some(Ok(b)) => Ok(Bounds {
            may_fault: b.may_fault || may_fault,
            ..b
        }),
        Some(fault) => fault,
    }
}

/// What `if test { then } else { otherwise }` may give: what each
/// branch the test may take gives, and a fault if the test may fault.
fn choose(test: &Bounded, then: Bounded, otherwise: Bounded) -> Bounded {
    let (yes, no, may_fault) = match test {
        Ok(Bounds {
            span: Span::Truth { yes, no },
            may_fault,
        }) => (*yes, *no, *may_fault),
        Ok(_) => return Err(Fault::Stuck),
        Err(fault) => return Err(fault.clone()),
    };
    let taken = match (yes, no) {
        (true, true) => join(then, otherwise),
        (true, false) => then,
        (false, true) => otherwise,
        (false, false) => return Err(Fault::Stuck),
    };
    match taken {
        Ok(b) => Ok(Bounds {
            may_fault: b.may_fault || may_fault,
            ..b
        }),
        other => other,
    }
}

fn said(b: bool) -> Bounded {
    Ok(Bounds::exactly(&Value::Truth(b)))
}

/// A range of numbers: its low end and its high end, `None` for none.
type Ends = (Option<Rational>, Option<Rational>);

fn ends(low: &Option<Rational>, high: &Option<Rational>) -> (End, End) {
    (End::low(low), End::high(high))
}

/// `+`, `-`, `*` on two ranges: the least and the most of what the ends
/// give. An end that is no end gives none.
fn arith(op: &Op, of: Numbers, a: &Ends, b: &Ends) -> Span {
    let ((al, ah), (bl, bh)) = (ends(&a.0, &a.1), ends(&b.0, &b.1));
    let at = |x: &End, y: &End, f: fn(&Rational, &Rational) -> Rational| match (x, y) {
        (End::At(x), End::At(y)) => Some(f(x, y)),
        _ => None,
    };
    match op {
        Op::Add => Span::Number(
            of,
            at(&al, &bl, Rational::plus),
            at(&ah, &bh, Rational::plus),
        ),
        Op::Sub => Span::Number(
            of,
            at(&al, &bh, Rational::minus),
            at(&ah, &bl, Rational::minus),
        ),
        _ => {
            let all = [al.times(&bl), al.times(&bh), ah.times(&bl), ah.times(&bh)];
            let low = all.iter().min().cloned().and_then(End::finite);
            let high = all.iter().max().cloned().and_then(End::finite);
            Span::Number(of, low, high)
        }
    }
}

/// `a / b` on two ranges: a fault when `b` is zero; any number, and a
/// possible fault, when `b` may be zero; else the least and the most of
/// what the ends give: a finite number over no end is near zero, and no
/// end over no end any number.
fn divide(of: Numbers, a: &Ends, b: &Ends, may_fault: bool, division: Division) -> Bounded {
    let zero = End::At(Rational::integer(0));
    let ((al, ah), (bl, bh)) = (ends(&a.0, &a.1), ends(&b.0, &b.1));
    if bl == zero && bh == zero {
        return Err(Fault::Op(Undefined::DivisionByZero));
    }
    if !(zero < bl || bh < zero) {
        return Ok(Bounds {
            span: Span::Number(of, None, None),
            may_fault: true,
        });
    }
    let over = |x: &End, y: &End| -> Option<End> {
        Some(match (x, y) {
            (End::At(x), End::At(y)) => End::At(x.over(y)?),
            (End::At(_), _) => zero.clone(),
            // No end over a number: no end, of the sign of the two.
            (_, End::At(y)) => x.times(&End::At(Rational::integer(
                y.cmp(&Rational::integer(0)) as i64
            ))),
            _ => return None,
        })
    };
    let all = [
        over(&al, &bl),
        over(&al, &bh),
        over(&ah, &bl),
        over(&ah, &bh),
    ];
    let (low, high) = match all.into_iter().collect::<Option<Vec<End>>>() {
        Some(all) => (
            all.iter().min().cloned().and_then(End::finite),
            all.iter().max().cloned().and_then(End::finite),
        ),
        None => (None, None),
    };
    // On whole numbers, the quotient rounded toward zero or down: both
    // keep order, so the ends rounded are the ends.
    let round = |q: Rational| match division {
        Division::TowardZero => q.toward_zero(),
        Division::Floor => q.floor(),
    };
    let (low, high) = match of {
        Numbers::Int | Numbers::Fixed(_) => (low.map(round), high.map(round)),
        Numbers::Real => (low, high),
    };
    Ok(Bounds {
        span: Span::Number(of, low, high),
        may_fault,
    })
}

/// `a % b` on two ranges of `Int`: a fault when `b` is zero; else of the
/// sign of `a`, no farther from zero than `a`, and nearer than `b`. A
/// possible fault when `b` may be zero.
fn remainder(a: &Ends, b: &Ends, may_fault: bool, division: Division) -> Bounded {
    let zero = Rational::integer(0);
    let at_least = |e: &Option<Rational>| e.as_ref().is_some_and(|e| *e >= zero);
    let at_most = |e: &Option<Rational>| e.as_ref().is_some_and(|e| *e <= zero);
    // Down, `%` takes the sign of `b`: the same as toward zero where `a`
    // and `b` have one sign.
    let same = (at_least(&a.0) && at_least(&b.0)) || (at_most(&a.1) && at_most(&b.1));
    if division == Division::TowardZero || same {
        return truncated(a, b, may_fault);
    }
    floored(a, b, may_fault)
}

/// `a % b` with `/` rounded down: of the sign of `b`, nearer zero than
/// `b`. A possible fault when `b` may be zero.
fn floored(a: &Ends, b: &Ends, may_fault: bool) -> Bounded {
    let zero = Rational::integer(0);
    let one = Rational::integer(1);
    let is = |e: &Option<Rational>, q: &Rational| e.as_ref() == Some(q);
    if is(&b.0, &zero) && is(&b.1, &zero) {
        return Err(Fault::Op(Undefined::DivisionByZero));
    }
    let may_be_zero =
        End::low(&b.0) <= End::At(zero.clone()) && End::At(zero.clone()) <= End::high(&b.1);
    if let ((Some(al), Some(ah)), (Some(bl), Some(bh))) = (a, b) {
        if al == ah && bl == bh {
            let at = al.to_integer().zip(bl.to_integer());
            if let Some((x, y)) = at.filter(|(_, y)| !y.is_zero()) {
                let r = Arithmetic { division: Division::Floor, ..Arithmetic::default() }.divide(&x, &y).1;
                return Ok(Bounds {
                    span: point(Numbers::Int, Rational::integer(r)),
                    may_fault,
                });
            }
        }
    }
    let most = match b {
        (Some(l), Some(h)) => Some(l.abs().max(h.abs()).minus(&one)),
        _ => None,
    };
    let positive = b.0.as_ref().is_some_and(|l| *l > zero);
    let negative = b.1.as_ref().is_some_and(|h| *h < zero);
    let low = match positive {
        true => Some(zero.clone()),
        false => most.as_ref().map(|m| zero.minus(m)),
    };
    let high = match negative {
        true => Some(zero.clone()),
        false => most.clone(),
    };
    Ok(Bounds {
        span: Span::Number(Numbers::Int, low, high),
        may_fault: may_fault || may_be_zero,
    })
}

/// `a % b` with `/` rounded toward zero.
fn truncated(a: &Ends, b: &Ends, may_fault: bool) -> Bounded {
    let zero = Rational::integer(0);
    let one = Rational::integer(1);
    let is = |e: &Option<Rational>, q: &Rational| e.as_ref() == Some(q);
    if is(&b.0, &zero) && is(&b.1, &zero) {
        return Err(Fault::Op(Undefined::DivisionByZero));
    }
    let may_be_zero =
        End::low(&b.0) <= End::At(zero.clone()) && End::At(zero.clone()) <= End::high(&b.1);
    // At two points, the remainder itself.
    if let ((Some(al), Some(ah)), (Some(bl), Some(bh))) = (a, b) {
        if al == ah && bl == bh {
            let r = al.to_integer().zip(bl.to_integer()).map(|(x, y)| x % y);
            if let Some(r) = r {
                return Ok(Bounds {
                    span: point(Numbers::Int, Rational::integer(r)),
                    may_fault,
                });
            }
        }
    }
    // The most |b| - 1 may be: none when b has no end.
    let most = match b {
        (Some(l), Some(h)) => Some(l.abs().max(h.abs()).minus(&one)),
        _ => None,
    };
    let low = match &a.0 {
        Some(l) if *l >= zero => Some(zero.clone()),
        l => match (l, &most) {
            (Some(l), Some(m)) => Some(l.clone().max(zero.minus(m))),
            (Some(l), None) => Some(l.clone()),
            (None, Some(m)) => Some(zero.minus(m)),
            (None, None) => None,
        },
    };
    let high = match &a.1 {
        Some(h) if *h <= zero => Some(zero.clone()),
        h => match (h, &most) {
            (Some(h), Some(m)) => Some(h.clone().min(m.clone())),
            (Some(h), None) => Some(h.clone()),
            (None, Some(m)) => Some(m.clone()),
            (None, None) => None,
        },
    };
    Ok(Bounds {
        span: Span::Number(Numbers::Int, low, high),
        may_fault: may_fault || may_be_zero,
    })
}

/// `a < b`, or `a <= b` when `or_equal`: whether it may be true, and
/// may be false.
fn less(a: &Ends, b: &Ends, or_equal: bool) -> Span {
    let ((al, ah), (bl, bh)) = (ends(&a.0, &a.1), ends(&b.0, &b.1));
    let (yes, no) = match or_equal {
        true => (al <= bh, ah > bl),
        false => (al < bh, ah >= bl),
    };
    Span::Truth { yes, no }
}

/// Whether two values in these spans may be equal, and may differ.
/// `None` for spans of different kinds.
fn compare(a: &Span, b: &Span) -> Option<(bool, bool)> {
    Some(match (a, b) {
        (Span::Truth { yes: ay, no: an }, Span::Truth { yes: by, no: bn }) => {
            ((*ay && *by) || (*an && *bn), (*ay && *bn) || (*an && *by))
        }
        (Span::Number(a, al, ah), Span::Number(b, bl, bh)) if a == b => {
            let ((al, ah), (bl, bh)) = (ends(al, ah), ends(bl, bh));
            let one = |l: &End, h: &End| matches!(l, End::At(_)) && l == h;
            (
                al <= bh && bl <= ah,
                !(one(&al, &ah) && one(&bl, &bh) && al == bl),
            )
        }
        (Span::Record(r, xs), Span::Record(s, ys)) if r == s && xs.len() == ys.len() => {
            let (mut equal, mut differ) = (true, false);
            for (x, y) in xs.iter().zip(ys) {
                let (e, d) = compare(x, y)?;
                equal &= e;
                differ |= d;
            }
            (equal, differ)
        }
        // Equal only in one variant both may be, each value it holds
        // equal; different in two variants, or in what one holds.
        // Any tree may be equal to a tree, or not.
        (Span::Variant(e, _), Span::Variant(f, _)) if e == f && (e.cut() || f.cut()) => {
            (true, true)
        }
        (Span::Variant(e, xs), Span::Variant(f, ys)) if e == f && xs.len() == ys.len() => {
            let may: Vec<usize> = (0..xs.len()).filter(|k| xs[*k].is_some()).collect();
            let other: Vec<usize> = (0..ys.len()).filter(|k| ys[*k].is_some()).collect();
            let (mut equal, mut differ) = (false, may.iter().any(|k| other.iter().any(|j| j != k)));
            for k in &may {
                if let (Some(x), Some(y)) = (&xs[*k], &ys[*k]) {
                    if x.len() != y.len() {
                        return None;
                    }
                    let (mut all_equal, mut one_differs) = (true, false);
                    for (a, b) in x.iter().zip(y) {
                        let (e, d) = compare(a, b)?;
                        all_equal &= e;
                        one_differs |= d;
                    }
                    equal |= all_equal;
                    differ |= one_differs;
                }
            }
            (equal, differ)
        }
        // Text: decided when both are known; else equal only at one
        // length both may have.
        (Span::Text(al, a), Span::Text(bl, b)) => match (a, b) {
            (Some(a), Some(b)) => (a == b, a != b),
            _ => (compare(al, bl)?.0, true),
        },
        (Span::Byte(a), Span::Byte(b)) => match (a, b) {
            (Some(a), Some(b)) => (a == b, a != b),
            _ => (true, true),
        },
        (Span::Char(a), Span::Char(b)) => match (a, b) {
            (Some(a), Some(b)) => (a == b, a != b),
            _ => (true, true),
        },
        (Span::Rest, Span::Rest) => (true, true),
        // Equal only at one length both may have, each value equal; they
        // differ in length, or in a value, unless both surely hold none.
        // Two of one length, each place known: place by place.
        (Span::Seq(t, al, _, af), Span::Seq(u, bl, _, bf))
            if t == u
                && one_length(al) == Some(af.len())
                && one_length(bl) == Some(af.len())
                && bf.len() == af.len() =>
        {
            let (mut equal, mut differ) = (true, false);
            for (x, y) in af.iter().zip(bf) {
                let (e, d) = compare(x, y)?;
                equal &= e;
                differ |= d;
            }
            (equal, differ)
        }
        (Span::Seq(t, al, ae, _), Span::Seq(u, bl, be, _)) if t == u => {
            let (same_length, other_length) = compare(al, bl)?;
            let (one_equal, one_differs) = compare(ae, be)?;
            let zero = Rational::integer(0);
            let may_be_empty =
                |l: &Span| matches!(l, Span::Number(_, Some(low), _) if low == &zero);
            let surely_empty = |l: &Span| matches!(l, Span::Number(_, Some(low), Some(high)) if low == &zero && high == &zero);
            (
                same_length && (one_equal || (may_be_empty(al) && may_be_empty(bl))),
                other_length || (one_differs && !(surely_empty(al) && surely_empty(bl))),
            )
        }
        _ => return None,
    })
}

/// `|a - b| <= tol`: whether it may be true, and may be false.
fn within(a: &Ends, b: &Ends, tol: &Ends) -> Span {
    let zero = End::At(Rational::integer(0));
    let Span::Number(_, low, high) = arith(&Op::Sub, Numbers::Real, a, b) else {
        return Span::Truth {
            yes: true,
            no: true,
        };
    };
    let (low, high) = ends(&low, &high);
    let (tl, th) = ends(&tol.0, &tol.1);
    let (near, far) = if low > zero {
        (low, high.abs())
    } else if high < zero {
        (high.abs(), low.abs())
    } else {
        (zero, low.abs().max(high.abs()))
    };
    Span::Truth {
        yes: near <= th,
        no: far > tl,
    }
}

/// `xs[i]` on bounds: any value `xs` holds, which may be none when `i`
/// may be below zero or at its length or past it; none at all when `i`
/// surely is.
fn index(
    length: &Span,
    each: &Span,
    first: &[Span],
    at: (&Option<Rational>, &Option<Rational>),
    may_fault: bool,
    text: bool,
) -> Bounded {
    let Span::Number(_, low, high) = length else {
        return Err(Fault::Stuck);
    };
    let zero = End::At(Rational::integer(0));
    let (il, ih) = ends(at.0, at.1);
    let (ll, lh) = ends(low, high);
    // The highest place a value may be at, and the lowest it surely is.
    let one = Rational::integer(1);
    let top = match &lh {
        End::At(h) => End::At(h.minus(&one)),
        other => other.clone(),
    };
    let surely_held = match &ll {
        End::At(l) => End::At(l.minus(&one)),
        other => other.clone(),
    };
    if ih < zero || il > top {
        // At one index and one length, said as `Exact` says it.
        let why = match (&il, &ih, &ll, &lh) {
            (End::At(i), End::At(j), End::At(n), End::At(m)) if i == j && n == m => match text {
                true => format!(
                    "the index is {}, and the text holds {} bytes",
                    i.numer(),
                    n.numer()
                ),
                false => format!(
                    "the index is {}, and the sequence holds {}",
                    i.numer(),
                    n.numer()
                ),
            },
            _ => "the index lies outside every place the sequence may have".to_string(),
        };
        return Err(Fault::Op(Undefined::Index(why)));
    }
    // At one place surely held: what is known of it.
    let span = match (&il, &ih) {
        (End::At(i), End::At(j)) if i == j => usize::try_from(i.numer())
            .ok()
            .and_then(|k| first.get(k))
            .unwrap_or(each)
            .clone(),
        _ => each.clone(),
    };
    Ok(Bounds {
        span,
        may_fault: may_fault || il < zero || ih > surely_held,
    })
}

/// The length of a join: the two lengths added.
fn join_lengths(a: &Span, b: &Span) -> Result<Span, Fault<Undefined>> {
    match (a, b) {
        (Span::Number(Numbers::Int, al, ah), Span::Number(Numbers::Int, bl, bh)) => Ok(arith(
            &Op::Add,
            Numbers::Int,
            &(al.clone(), ah.clone()),
            &(bl.clone(), bh.clone()),
        )),
        _ => Err(Fault::Stuck),
    }
}

/// A truth, said.
fn said_span(b: bool) -> Span {
    Span::Truth { yes: b, no: !b }
}

/// The prefix's length may be at most the whole's: else it surely does
/// not start the whole.
fn compare_lengths_may_fit(whole: &Span, prefix: &Span) -> bool {
    match (whole, prefix) {
        (Span::Number(_, _, wh), Span::Number(_, pl, _)) => End::low(pl) <= End::high(wh),
        _ => true,
    }
}

/// A sequence holding values in these spans, each place known: of one
/// length, `None` when two spans are of different kinds.
fn held(t: &Type, holds: Vec<Span>) -> Option<Span> {
    let mut each: Option<Span> = None;
    for s in &holds {
        each = Some(match each {
            None => s.clone(),
            Some(e) => hull(&e, s)?,
        });
    }
    Some(Span::Seq(
        t.clone(),
        Box::new(point(
            Numbers::Int,
            Rational::integer(BigInt::from(holds.len())),
        )),
        Box::new(each.unwrap_or_else(|| Bounds::any(t).span)),
        holds,
    ))
}

/// The length of a sequence when it is one number, and fits a `usize`.
fn one_length(length: &Span) -> Option<usize> {
    match length {
        Span::Number(_, Some(l), Some(h)) if l == h => usize::try_from(l.numer()).ok(),
        _ => None,
    }
}

impl Reading for Ranges {
    type Standard = Simulation;
    type Value = Bounds;
    type Fault = Undefined;

    fn has_type(&self, value: &Bounds, of: &Type) -> bool {
        fits(&value.span, of)
    }

    fn apply(&self, op: &Op, args: &[Bounded]) -> Bounded {
        // Two small frames, so that the large one is not held while a
        // callee's body runs.
        match op {
            Op::Call(f, _) => self.call_strict(f, args),
            Op::Calls(_) | Op::Route(_) | Op::Traced => self.traced(op, args),
            _ => self.plain(op, args),
        }
    }

    fn bind(
        &self,
        op: &Op,
        args: &[Bounded],
        run: &mut dyn FnMut(usize, &[Bounded]) -> Bounded,
    ) -> Bounded {
        match (op, args) {
            (Op::Let, [value, _]) => run(1, std::slice::from_ref(value)),
            (Op::All, [lo, hi, _]) => all(lo, hi, run),
            // By bounds: `p` with each name any value of its type, true
            // when that is surely true, else either.
            (Op::Every(ts), [_]) => {
                let given: Vec<Bounded> = ts.iter().map(|t| Ok(Bounds::any(t))).collect();
                let sure = run(0, &given).ok().and_then(|b| b.surely()) == Some(true);
                Ok(Bounds {
                    span: Span::Truth { yes: true, no: !sure },
                    may_fault: false,
                })
            }
            (Op::Route(_), _) => self.traced(op, args),
            // A loop by bounds: any value of what it carries, perhaps no
            // value (a fault inside, or the budget).
            (Op::Fold, [xs, start, _]) => loop_bounds(Some(xs), start),
            (Op::Until, [start, _, _]) => loop_bounds(None, start),
            (Op::Match(whole), [scrutinee, ..]) => match_bounds(whole, scrutinee, run),
            _ => Err(Fault::Stuck),
        }
    }
}

/// `match` by bounds, in a frame of its own: `bind` is on the path of
/// every level.
#[inline(never)]
fn match_bounds(
    whole: &Enum,
    scrutinee: &Bounded,
    run: &mut dyn FnMut(usize, &[Bounded]) -> Bounded,
) -> Bounded {
    let mut arm = |k: usize, holds: &[Span]| {
        let holds: Vec<Bounded> = holds
            .iter()
            .map(|s| {
                Ok(Bounds {
                    span: s.clone(),
                    may_fault: false,
                })
            })
            .collect();
        run(1 + k, &holds)
    };
    arms(whole, scrutinee, &mut arm)
}

impl Ranges {
    /// What a function with no body gives, by bounds: any value of its
    /// type, cut by what its claims promise, read at these arguments.
    /// Promises that keep nothing cut nothing (agree says so, A004).
    fn promised(&self, f: &str, callee: &Callee, args: &[Bounds]) -> Bounds {
        let any = Bounds::any(&callee.gives);
        let Some(p) = callee.promises.as_ref().filter(|p| !p.claims.is_empty()) else {
            return any;
        };
        // A promise may call the function again: there, only its type.
        let promising = || {
            self.calls
                .memo
                .promising
                .lock()
                .unwrap_or_else(|e| e.into_inner())
        };
        if !promising().insert(f.to_string()) {
            return any;
        }
        let gives = self.promised_by(f, callee, p, args, any);
        promising().remove(f);
        gives
    }

    fn promised_by(
        &self,
        f: &str,
        callee: &Callee,
        p: &Promises,
        args: &[Bounds],
        any: Bounds,
    ) -> Bounds {
        let Ok(_active) = self.calls.enter(f) else {
            return any;
        };
        let mut over = callee.takes.clone();
        over.push((p.gives.clone(), callee.gives.clone()));
        let mut bounds: BTreeMap<String, Bounds> = callee
            .takes
            .iter()
            .map(|(n, _)| n.clone())
            .zip(args.iter().cloned())
            .collect();
        bounds.insert(p.gives.clone(), any.clone());
        let all = p
            .claims
            .iter()
            .map(|(_, c)| c.clone())
            .reduce(|a, b| Expression::Apply(Op::And, vec![plain_arg(a), plain_arg(b)]))
            .expect("not empty");
        match self.kept(&over, &bounds, &all) {
            Some(kept) => {
                let gives = kept.get(&p.gives).cloned().unwrap_or(any);
                if gives != Bounds::any(&callee.gives) {
                    let mut read = self
                        .calls
                        .memo
                        .read
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    read.extend(p.claims.iter().map(|(path, _)| path.clone()));
                }
                gives
            }
            None => any,
        }
    }

    /// The bounds of each name in `over` that `e` keeps, when `e` is
    /// true: each comparison of a name with what bounds give of the other
    /// side, among the `&&` at the top of `e`, cuts that name's span, one
    /// name at a time. `None` when a span is cut to nothing: `e` is true
    /// nowhere in `bounds`. Strict on whole numbers, not on `Real`, where the end
    /// stays in.
    pub fn kept(
        &self,
        over: &[(String, Type)],
        bounds: &BTreeMap<String, Bounds>,
        e: &Expression<Op>,
    ) -> Option<BTreeMap<String, Bounds>> {
        let mut kept = bounds.clone();
        let mut todo = vec![e];
        while let Some(e) = todo.pop() {
            let Expression::Apply(op, args) = e else {
                continue;
            };
            if args.iter().any(|a| !a.binds.is_empty()) {
                continue;
            }
            let (a, b) = match (op, args.as_slice()) {
                (Op::And, [a, b]) => {
                    todo.extend([&a.body, &b.body]);
                    continue;
                }
                (Op::Less | Op::AtMost | Op::Equal, [a, b]) => (&a.body, &b.body),
                _ => continue,
            };
            // `n < x` cuts n's high end, `x < n` its low end.
            for (name, other, n_low) in [(a, b, false), (b, a, true)] {
                let Expression::Name(n) = name else { continue };
                let Some(Bounds {
                    span: Span::Number(numbers, low, high),
                    may_fault,
                }) = kept.get(n).cloned()
                else {
                    continue;
                };
                let whole =
                    numbers.whole() || over.iter().any(|(m, t)| m == n && t == &Type::Int);
                let Ok(Bounds {
                    span: Span::Number(_, ol, oh),
                    ..
                }) = eval(self, &kept, other)
                else {
                    continue;
                };
                let strict = whole && matches!(op, Op::Less);
                let one = Rational::integer(1);
                let (mut low, mut high) = (low, high);
                if n_low || matches!(op, Op::Equal) {
                    // x <= n: n is at least the least x; x < n on Int, one more.
                    if let Some(l) = &ol {
                        let l = match whole {
                            true if strict => l.floor().plus(&one),
                            true => l.ceil(),
                            false => l.clone(),
                        };
                        low = Some(low.map_or(l.clone(), |x| x.max(l)));
                    }
                }
                if !n_low || matches!(op, Op::Equal) {
                    if let Some(h) = &oh {
                        let h = match whole {
                            true if strict => h.ceil().minus(&one),
                            true => h.floor(),
                            false => h.clone(),
                        };
                        high = Some(high.map_or(h.clone(), |x| x.min(h)));
                    }
                }
                if let (Some(l), Some(h)) = (&low, &high) {
                    if l > h {
                        return None;
                    }
                }
                kept.insert(
                    n.clone(),
                    Bounds {
                        span: Span::Number(numbers, low, high),
                        may_fault,
                    },
                );
            }
        }
        Some(kept)
    }
}

impl Ranges {
    /// The calls of a run: any, by bounds, perhaps none (dry run, choice
    /// S4); a route any truth. In a frame of their own.
    #[inline(never)]
    fn traced(&self, op: &Op, args: &[Bounded]) -> Bounded {
        match op {
            Op::Calls(f) => {
                let t = calls_type(self.calls.get(f).ok_or(Fault::Stuck)?).ok_or(Fault::Stuck)?;
                Ok(Bounds { may_fault: true, ..Bounds::any(&t) })
            }
            Op::Route(_) => Ok(Bounds { may_fault: true, ..Bounds::any(&Type::Truth) }),
            _ => args.first().cloned().unwrap_or(Err(Fault::Stuck)),
        }
    }
}

impl Ranges {
    #[inline(never)]
    fn call_strict(&self, f: &str, args: &[Bounded]) -> Bounded {
        self.call(f, &strict(args)?)
    }
    /// Every operation but a call.
    #[inline(never)]
    fn plain(&self, op: &Op, args: &[Bounded]) -> Bounded {
        match (op, args) {
            (Op::If, [test, then, otherwise]) => {
                return choose(test, then.clone(), otherwise.clone())
            }
            (Op::And, [a, b]) => return choose(a, b.clone(), said(false)),
            // Arms that bind nothing: each computed, the possible joined.
            (Op::Match(whole), [scrutinee, given @ ..]) => {
                return arms(whole, scrutinee, &mut |k, _| {
                    given.get(k).cloned().unwrap_or(Err(Fault::Stuck))
                })
            }
            (Op::Or, [a, b]) => return choose(a, said(true), b.clone()),
            _ => {}
        }
        let args = strict(args)?;
        let how = self.calls.arithmetic;
        let may_fault = args.iter().any(|b| b.may_fault);
        let spans: Vec<&Span> = args.iter().map(|b| &b.span).collect();
        let n = |s: &Span| match s {
            Span::Number(of, low, high) => Some((*of, (low.clone(), high.clone()))),
            _ => None,
        };
        let typed: Vec<(Numbers, Ends)> = spans.iter().filter_map(|s| n(s)).collect();
        // Numbers of one type only, as the types say.
        let of = typed.first().map_or(Numbers::Real, |(of, _)| *of);
        let numbers: Vec<Ends> =
            if typed.len() == spans.len() && typed.iter().all(|(o, _)| *o == of) {
                typed.into_iter().map(|(_, e)| e).collect()
            } else {
                vec![]
            };
        let span = match (op, spans.as_slice()) {
            (Op::Truth(_) | Op::Int(_) | Op::Real(_) | Op::Fixed(..), []) => {
                let exact = Exact::default().apply(op, &[])?;
                Bounds::exactly(&exact).span
            }
            (Op::Widen(to), [Span::Number(Numbers::Fixed(from), low, high)]) => match to {
                None => Span::Number(Numbers::Int, low.clone(), high.clone()),
                Some(m) if m.widens(*from) => Span::Number(Numbers::Fixed(*m), low.clone(), high.clone()),
                Some(_) => return Err(Fault::Stuck),
            },
            (Op::Narrow(m), [Span::Number(Numbers::Int, low, high)]) => {
                let span = Span::Number(Numbers::Fixed(*m), low.clone(), high.clone());
                return kept_in(Numbers::Fixed(*m), Ok(Bounds { span, may_fault }), Arithmetic::default());
            }
            (Op::As(None), [Span::Number(Numbers::Int | Numbers::Fixed(_), low, high)]) => {
                Span::Number(Numbers::Int, low.clone(), high.clone())
            }
            // Past the range, whatever the model's overflow: `as` says
            // the value fits.
            (Op::As(Some(m)), [Span::Number(Numbers::Int | Numbers::Fixed(_), low, high)]) => {
                let span = Span::Number(Numbers::Fixed(*m), low.clone(), high.clone());
                let fail = Arithmetic { overflow: Overflow::Fail, ..Arithmetic::default() };
                return kept_in(Numbers::Fixed(*m), Ok(Bounds { span, may_fault }), fail);
            }
            (Op::Not, [Span::Truth { yes, no }]) => Span::Truth { yes: *no, no: *yes },
            (Op::Add | Op::Sub | Op::Mul, [_, _]) if numbers.len() == 2 => {
                return kept_in(of, Ok(Bounds { span: arith(op, of, &numbers[0], &numbers[1]), may_fault }), how)
            }
            (Op::Div, [_, _]) if numbers.len() == 2 => {
                return kept_in(of, divide(of, &numbers[0], &numbers[1], may_fault, how.division), how)
            }
            (Op::Rem, [_, _]) if numbers.len() == 2 && of.whole() => {
                // `MIN % -1` has a quotient past the type: no value when
                // overflow fails, as in Rust (red team, 2026-11-28).
                let quotient_past = match of {
                    Numbers::Fixed(m) if m.signed && how.overflow == Overflow::Fail => {
                        let (lowest, minus_one) = (Rational::integer(m.lowest()), Rational::integer(-1));
                        let (a, b) = (&numbers[0], &numbers[1]);
                        a.0.as_ref().is_none_or(|l| *l <= lowest)
                            && b.0.as_ref().is_none_or(|l| *l <= minus_one)
                            && b.1.as_ref().is_none_or(|h| *h >= minus_one)
                    }
                    _ => false,
                };
                return kept_in(of, remainder(&numbers[0], &numbers[1], may_fault || quotient_past, how.division), how);
            }
            (Op::Less, [_, _]) if numbers.len() == 2 => less(&numbers[0], &numbers[1], false),
            (Op::AtMost, [_, _]) if numbers.len() == 2 => less(&numbers[0], &numbers[1], true),
            (Op::Equal, [a, b]) => match compare(a, b) {
                Some((yes, no)) => Span::Truth { yes, no },
                None => return Err(Fault::Stuck),
            },
            (Op::Within, [_, _, _]) if numbers.len() == 3 => {
                within(&numbers[0], &numbers[1], &numbers[2])
            }
            (Op::Make(r), fields) if fits_fields(fields, r, |s, f| fits(s, f)) => {
                Span::Record(r.clone(), fields.iter().map(|s| (*s).clone()).collect())
            }
            (Op::Variant(e, i), holds)
                if e.variants.get(*i).is_some_and(|(_, ts)| {
                    ts.len() == holds.len() && holds.iter().zip(ts).all(|(s, t)| fits(s, t))
                }) =>
            {
                Span::Variant(
                    e.clone(),
                    (0..e.variants.len())
                        .map(|k| (k == *i).then(|| holds.iter().map(|s| (*s).clone()).collect()))
                        .collect(),
                )
            }
            (Op::Field(name), [Span::Record(r, spans)]) => {
                match r.field(name).and_then(|(place, _)| spans.get(place)) {
                    Some(s) => s.clone(),
                    None => return Err(Fault::Stuck),
                }
            }
            (Op::Seq(t), holds) if holds.iter().all(|s| fits(s, t)) => {
                held(t, holds.iter().map(|s| (*s).clone()).collect()).ok_or(Fault::Stuck)?
            }
            (Op::Len, [Span::Seq(_, length, _, _)]) => (**length).clone(),
            (
                Op::Index,
                [Span::Seq(_, length, each, first), Span::Number(Numbers::Int, il, ih)],
            ) => return index(length, each, first, (il, ih), may_fault, false),
            // Text: what is known of it; its bytes when it is known.
            (Op::Text(_) | Op::Char(_), []) => {
                let exact = Exact::default().apply(op, &[])?;
                Bounds::exactly(&exact).span
            }
            (Op::Len, [Span::Text(length, _)]) => (**length).clone(),
            (Op::Index, [Span::Text(length, known), Span::Number(Numbers::Int, il, ih)]) => {
                let bytes: Vec<Span> = known
                    .iter()
                    .flat_map(|k| k.bytes().map(|b| Span::Byte(Some(b))))
                    .collect();
                return index(length, &Span::Byte(None), &bytes, (il, ih), may_fault, true);
            }
            (Op::Join, [Span::Text(al, a), Span::Text(bl, b)]) => {
                let length = join_lengths(al, bl)?;
                let known = match (a, b) {
                    (Some(a), Some(b)) => Some(format!("{a}{b}")),
                    _ => None,
                };
                Span::Text(Box::new(length), known)
            }
            (Op::Join, [Span::Seq(t, al, ae, af), Span::Seq(u, bl, be, bf)]) if t == u => {
                let length = join_lengths(al, bl)?;
                // The places surely held: all of `a`'s, then `b`'s when
                // `a` is of one length.
                let first = match one_length(al) {
                    Some(n) if n == af.len() => [af.clone(), bf.clone()].concat(),
                    _ => af.clone(),
                };
                // An empty side adds nothing to what each place may be.
                let each = match (one_length(al), one_length(bl)) {
                    (Some(0), _) => (**be).clone(),
                    (_, Some(0)) => (**ae).clone(),
                    _ => hull(ae, be).ok_or(Fault::Stuck)?,
                };
                Span::Seq(t.clone(), Box::new(length), Box::new(each), first)
            }
            (Op::StartsWith, [Span::Text(al, a), Span::Text(bl, b)]) => match (a, b) {
                (Some(a), Some(b)) => said_span(a.starts_with(b.as_str())),
                (_, Some(b)) if b.is_empty() => said_span(true),
                _ => Span::Truth {
                    yes: compare_lengths_may_fit(al, bl),
                    no: true,
                },
            },
            (Op::EndsWith | Op::Contains, [Span::Text(al, a), Span::Text(bl, b)]) => match (a, b) {
                (Some(a), Some(b)) => said_span(match op {
                    Op::EndsWith => a.ends_with(b.as_str()),
                    _ => a.contains(b.as_str()),
                }),
                (_, Some(b)) if b.is_empty() => said_span(true),
                _ => Span::Truth {
                    yes: compare_lengths_may_fit(al, bl),
                    no: true,
                },
            },
            (Op::EndsWith, [Span::Seq(t, al, _, _), Span::Seq(u, bl, _, _)]) if t == u => match one_length(bl) {
                Some(0) => said_span(true),
                _ => Span::Truth {
                    yes: compare_lengths_may_fit(al, bl),
                    no: true,
                },
            },
            (Op::StartsWith, [Span::Seq(t, al, _, af), Span::Seq(u, bl, _, bf)]) if t == u => {
                match (one_length(al), one_length(bl)) {
                    (_, Some(0)) => said_span(true),
                    (Some(n), Some(m)) if n == af.len() && m == bf.len() => {
                        if m > n {
                            said_span(false)
                        } else {
                            let (mut yes, mut no) = (true, false);
                            for (x, y) in af.iter().zip(bf) {
                                let (e, d) = compare(x, y).ok_or(Fault::Stuck)?;
                                yes &= e;
                                no |= d;
                            }
                            Span::Truth { yes, no }
                        }
                    }
                    _ => Span::Truth {
                        yes: compare_lengths_may_fit(al, bl),
                        no: true,
                    },
                }
            }
            (Op::Less | Op::AtMost, [Span::Text(_, a), Span::Text(_, b)]) => match (a, b) {
                (Some(a), Some(b)) => said_span(match op {
                    Op::Less => a.as_bytes() < b.as_bytes(),
                    _ => a.as_bytes() <= b.as_bytes(),
                }),
                _ => Span::Truth {
                    yes: true,
                    no: true,
                },
            },
            (Op::Less | Op::AtMost, [Span::Char(a), Span::Char(b)]) => match (a, b) {
                (Some(a), Some(b)) => said_span(match op {
                    Op::Less => a.as_bytes() < b.as_bytes(),
                    _ => a.as_bytes() <= b.as_bytes(),
                }),
                _ => Span::Truth {
                    yes: true,
                    no: true,
                },
            },
            (Op::Decoded, [s @ Span::Seq(..)]) => (*s).clone(),
            // A text known: its letters, each known; else any letters,
            // no more than its bytes.
            (Op::Decoded, [Span::Text(length, known)]) => match known {
                Some(s) => {
                    let exact = Exact::default().apply(op, &[Ok(Value::Text(s.clone()))])?;
                    Bounds::exactly(&exact).span
                }
                None => {
                    let high = match &**length {
                        Span::Number(_, _, high) => high.clone(),
                        _ => None,
                    };
                    Span::Seq(
                        Type::Char,
                        Box::new(Span::Number(Numbers::Int, Some(Rational::integer(BigInt::from(0))), high)),
                        Box::new(Span::Char(None)),
                        vec![],
                    )
                }
            },
            _ => return Err(Fault::Stuck),
        };
        Ok(Bounds { span, may_fault })
    }
}

/// `(lo..hi).all(|x| p)` on bounds. When `lo` and `hi` are each one
/// number, `p` is read at each number in turn, as `&&` reads it, so
/// nothing is lost on points. Else `p` is read once, with `x` anywhere
/// the range may reach, and the range may be empty.
#[inline(never)]
fn all(lo: &Bounded, hi: &Bounded, run: &mut dyn FnMut(usize, &[Bounded]) -> Bounded) -> Bounded {
    let (lo, hi) = match (lo, hi) {
        (Ok(lo), Ok(hi)) => (lo, hi),
        (Err(fault), _) | (_, Err(fault)) => return Err(fault.clone()),
    };
    let gives = match (&lo.span, &hi.span) {
        (Span::Number(_, Some(ll), Some(lh)), Span::Number(_, Some(hl), Some(hh)))
            if ll == lh && hl == hh =>
        {
            all_points(ll, hl, run)
        }
        (Span::Number(_, ll, lh), Span::Number(_, hl, hh)) => {
            all_once(&(ll.clone(), lh.clone()), &(hl.clone(), hh.clone()), run)
        }
        _ => Err(Fault::Stuck),
    };
    gives.map(|b| Bounds {
        may_fault: b.may_fault || lo.may_fault || hi.may_fault,
        ..b
    })
}

/// `p` at each number from `lo` up to `hi`, as `&&` reads it, until the
/// outcome can no longer be true: no number after can change it.
#[inline(never)]
fn all_points(
    lo: &Rational,
    hi: &Rational,
    run: &mut dyn FnMut(usize, &[Bounded]) -> Bounded,
) -> Bounded {
    let (mut x, mut so_far) = (lo.clone(), said(true));
    let may_be_true = |b: &Bounded| {
        matches!(
            b,
            Ok(Bounds {
                span: Span::Truth { yes: true, .. },
                ..
            })
        )
    };
    while &x < hi && may_be_true(&so_far) {
        so_far = and_at(so_far, &x, run);
        x = x.plus(&Rational::integer(1));
    }
    so_far
}

/// `so_far && p`, `p` read with `x` at one number.
#[inline(never)]
fn and_at(
    so_far: Bounded,
    x: &Rational,
    run: &mut dyn FnMut(usize, &[Bounded]) -> Bounded,
) -> Bounded {
    let p = read_at(point(Numbers::Int, x.clone()), run);
    choose(&so_far, p, said(false))
}

/// `p` read with `x` in `span`.
#[inline(never)]
fn read_at(span: Span, run: &mut dyn FnMut(usize, &[Bounded]) -> Bounded) -> Bounded {
    run(
        2,
        &[Ok(Bounds {
            span,
            may_fault: false,
        })],
    )
}

/// `p` once, with `x` anywhere from the least `lo` to the most `hi`, `hi`
/// left out. True when the range may be empty.
#[inline(never)]
fn all_once(low: &Ends, high: &Ends, run: &mut dyn FnMut(usize, &[Bounded]) -> Bounded) -> Bounded {
    let top = high.1.as_ref().map(|hh| hh.minus(&Rational::integer(1)));
    if let (Some(ll), Some(top)) = (&low.0, &top) {
        if top < ll {
            return said(true);
        }
    }
    let may_be_empty = match (&low.1, &high.0) {
        (Some(lh), Some(hl)) => lh >= hl,
        _ => true,
    };
    match read_at(Span::Number(Numbers::Int, low.0.clone(), top), run) {
        Ok(Bounds {
            span: Span::Truth { yes, no },
            may_fault,
        }) => Ok(Bounds {
            span: Span::Truth {
                yes: yes || may_be_empty,
                no,
            },
            may_fault,
        }),
        Ok(_) => Err(Fault::Stuck),
        Err(Fault::Op(_)) if may_be_empty => Ok(Bounds {
            may_fault: true,
            ..Bounds::exactly(&Value::Truth(true))
        }),
        Err(fault) => Err(fault),
    }
}

/// `a` is `b`, each written to any depth where a tree holds itself: a
/// record or an enum is told by its name and arguments.
pub(crate) fn same_but_cut(a: &Type, b: &Type) -> bool {
    match (a, b) {
        (Type::Record(x), Type::Record(y)) if !x.name.is_empty() => x.name == y.name && x.args == y.args,
        (Type::Enum(x), Type::Enum(y)) => x.name == y.name && x.args == y.args,
        (Type::Seq(x), Type::Seq(y)) => same_but_cut(x, y),
        _ => a == b,
    }
}

/// Every tuple of values of `types`, when each is finite and there are at
/// most `most`: truths, and enums whose variants hold nothing.
fn every_value(types: &[Type], most: usize) -> Option<Vec<Vec<Value>>> {
    let mut tuples: Vec<Vec<Value>> = vec![vec![]];
    for t in types {
        let values: Vec<Value> = match t {
            Type::Truth => vec![Value::Truth(false), Value::Truth(true)],
            Type::Enum(e) if e.variants.iter().all(|(_, holds)| holds.is_empty()) => {
                (0..e.variants.len()).map(|i| Value::Variant(e.clone(), i, vec![])).collect()
            }
            _ => return None,
        };
        let mut next = vec![];
        for t in &tuples {
            for v in &values {
                let mut t = t.clone();
                t.push(v.clone());
                next.push(t);
            }
        }
        if next.len() > most {
            return None;
        }
        tuples = next;
    }
    Some(tuples)
}
