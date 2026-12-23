//! The patterns of a `match`, as in Rust: `_`, a name, a variant with a
//! pattern for each thing it holds, a tuple or a record with a pattern for
//! each field, at any depth: `Err(Failure::Refused(code))`.
//!
//! The language has one `match`, on one enum, one arm per variant
//! (`Op::Match`). A `match` written with patterns is read as such matches,
//! one inside another, so what runs, checks, splits cases and writes Rust
//! knows only that one. `lower` does it: arms are tried in order, every
//! case needs an arm, and an arm no case reaches is told.

use std::collections::BTreeSet;

use crate::expression::{free, Arg, Expression};
use crate::simulation::{Enum, Op, Pat, Record};

type E = Expression<Op>;

/// Why arms make no `match`.
pub(crate) enum Wrong {
    /// The cases no arm matches, each as a pattern.
    Missed(Vec<String>),
    /// The arm at this place, never taken.
    Unused(usize),
}

/// An arm on the way down: its place, a pattern for each value still to
/// read, and the names bound so far, each with the value it is bound to.
#[derive(Clone)]
struct Row {
    arm: usize,
    left: Vec<Pat>,
    bound: Vec<(String, E)>,
}

struct Lowering<'a> {
    arms: &'a [(Pat, E)],
    /// Each arm's body reads these, bound outside its pattern.
    outer: Vec<BTreeSet<String>>,
    taken: BTreeSet<String>,
    used: Vec<bool>,
    missed: Vec<String>,
}

/// Where the next value read goes in the case being told.
const HERE: char = '\u{0}';

/// `match read { … }` of these arms, `scope` the names around it.
pub(crate) fn lower(read: E, arms: &[(Pat, E)], scope: &BTreeSet<String>) -> Result<E, Wrong> {
    let mut taken = scope.clone();
    taken.extend(free(&read));
    let mut outer = vec![];
    for (p, body) in arms {
        let names: BTreeSet<String> = p.names().into_iter().cloned().collect();
        let reads: BTreeSet<String> = free(body).into_iter().collect();
        outer.push(reads.difference(&names).cloned().collect());
        taken.extend(names);
        taken.extend(reads);
    }
    let mut l = Lowering { arms, outer, taken, used: vec![false; arms.len()], missed: vec![] };
    let rows: Vec<Row> = arms.iter().enumerate().map(|(arm, (p, _))| Row { arm, left: vec![p.clone()], bound: vec![] }).collect();
    // What is read is computed once: named, unless one `match` reads it
    // and nothing else does, or it is a tuple taken apart where written.
    let apart = matches!(&read, Expression::Apply(Op::Make(_), _)) && arms.iter().any(|(p, _)| matches!(p, Pat::Fields(..)));
    let once = arms.iter().any(|(p, _)| matches!(p, Pat::Variant(..))) && !arms.iter().any(|(p, _)| matches!(p, Pat::Bind(_)));
    let tree = match &read {
        Expression::Name(_) => l.tree(&[read], rows, &HERE.to_string()),
        _ if apart || once => l.tree(&[read], rows, &HERE.to_string()),
        _ => {
            let name = match arms.iter().any(|(p, _)| !p.names().is_empty() || !matches!(p, Pat::Any | Pat::Bind(_))) {
                true => l.name(&rows, 0, &[], &[]),
                false => "_".to_string(),
            };
            let tree = l.tree(&[Expression::Name(name.clone())], rows, &HERE.to_string());
            named(name, read, tree)
        }
    };
    if !l.missed.is_empty() {
        return Err(Wrong::Missed(l.missed));
    }
    match l.used.iter().position(|u| !u) {
        Some(k) => Err(Wrong::Unused(k)),
        None => Ok(tree),
    }
}

/// `let name = value; body`.
fn named(name: String, value: E, body: E) -> E {
    Expression::Apply(Op::Let, vec![Arg { binds: vec![], body: value }, Arg { binds: vec![name], body }])
}

impl Lowering<'_> {
    /// The rows as one expression: `values` still to be read, each row
    /// with a pattern for each. `case` is what was read so far, as a
    /// pattern, `HERE` where each value of `values` goes.
    fn tree(&mut self, values: &[E], mut rows: Vec<Row>, case: &str) -> E {
        // The rows below one that takes everything left are not reached.
        if let Some(k) = rows.iter().position(|r| r.left.iter().all(Pat::always)) {
            rows.truncate(k + 1);
        }
        let Some(first) = rows.first() else {
            self.missed.push(case.replace(HERE, "_"));
            return Expression::Name("_".to_string());
        };
        let Some((value, others)) = values.split_first() else {
            self.used[first.arm] = true;
            return self.taken(&first.clone());
        };
        let fields = rows.iter().find_map(|r| match &r.left[0] {
            Pat::Fields(record, _) => Some(record.clone()),
            _ => None,
        });
        if let Some(record) = fields {
            return self.fields(&record, value, others, rows, case);
        }
        let variant = rows.iter().find_map(|r| match &r.left[0] {
            Pat::Variant(e, _, _) => Some(e.clone()),
            _ => None,
        });
        if let Some(e) = variant {
            return self.variants(&e, value, others, rows, case);
        }
        let rows = rows.into_iter().map(|r| past(r, value, 0)).collect();
        self.tree(others, rows, &case.replacen(HERE, "_", 1))
    }

    /// `value` taken apart field by field: each read before `others`.
    fn fields(&mut self, record: &Record, value: &E, others: &[E], rows: Vec<Row>, case: &str) -> E {
        let n = record.fields.len();
        let written = match value {
            Expression::Apply(Op::Make(_), items) if items.len() == n => Some(items),
            _ => None,
        };
        // Each row with what it binds the whole to, then a pattern a field.
        let mut apart: Vec<Row> = rows
            .into_iter()
            .map(|mut r| match r.left[0].clone() {
                Pat::Fields(_, ps) => {
                    r.left.splice(0..1, ps);
                    r
                }
                _ => past(r, value, n),
            })
            .collect();
        let mut lets: Vec<(String, E)> = vec![];
        let mut items: Vec<E> = vec![];
        for k in 0..n {
            let item = match written {
                Some(items) => items[k].body.clone(),
                None => Expression::Apply(Op::Field(record.fields[k].0.clone()), vec![Arg { binds: vec![], body: value.clone() }]),
            };
            let read = written.is_some() || apart.iter().any(|r| !matches!(r.left[k], Pat::Any));
            items.push(match (&item, read) {
                (Expression::Name(_), _) | (_, false) => item,
                _ => {
                    let around: Vec<E> = items.iter().chain(others).chain(written.into_iter().flatten().map(|a| &a.body)).chain([value]).cloned().collect();
                    let name = self.name(&apart, k, &around, &[]);
                    lets.push((name.clone(), item));
                    Expression::Name(name)
                }
            });
        }
        // The whole of a tuple taken apart where it is written, bound by
        // a row, is made again of what was read of it.
        if let (Some(_), Expression::Apply(op, _)) = (written, value) {
            let again = Expression::Apply(op.clone(), items.iter().map(|i| Arg { binds: vec![], body: i.clone() }).collect());
            for (_, to) in apart.iter_mut().flat_map(|r| r.bound.iter_mut()).filter(|(_, to)| to == value) {
                *to = again.clone();
            }
        }
        let holes = vec![HERE.to_string(); n].join(", ");
        let shown = match record.name.as_str() {
            "" => format!("({holes})"),
            name if crate::simulation::positional(record.fields.iter().map(|(f, _)| f.as_str())) => format!("{name}({holes})"),
            name => format!("{name} {{ {} }}", record.fields.iter().map(|(f, _)| format!("{f}: {HERE}")).collect::<Vec<_>>().join(", ")),
        };
        let tree = self.tree(&[items, others.to_vec()].concat(), apart, &case.replacen(HERE, &shown, 1));
        lets.into_iter().rev().fold(tree, |body, (n, v)| named(n, v, body))
    }

    /// `match value`, an arm for each variant of `e`, what it holds read
    /// before `others`.
    fn variants(&mut self, e: &Enum, value: &E, others: &[E], rows: Vec<Row>, case: &str) -> E {
        let mut args = vec![Arg { binds: vec![], body: value.clone() }];
        for (i, (_, held)) in e.variants.iter().enumerate() {
            let mut here: Vec<Row> = rows
                .iter()
                .filter_map(|r| match &r.left[0] {
                    Pat::Variant(_, j, ps) if *j == i => {
                        let mut r = r.clone();
                        r.left.splice(0..1, ps.iter().cloned());
                        Some(r)
                    }
                    Pat::Variant(..) => None,
                    _ => Some(past(r.clone(), value, held.len())),
                })
                .collect();
            if let Some(k) = here.iter().position(|r| r.left.iter().all(Pat::always)) {
                here.truncate(k + 1);
            }
            let mut binds: Vec<String> = vec![];
            for k in 0..held.len() {
                binds.push(match here.iter().all(|r| matches!(r.left[k], Pat::Any)) {
                    true => "_".to_string(),
                    false => self.name(&here, k, others, &binds),
                });
            }
            let values: Vec<E> = binds.iter().cloned().map(Expression::Name).chain(others.iter().cloned()).collect();
            let name = crate::print::variant_name(e, i);
            let holes = vec![HERE.to_string(); held.len()].join(", ");
            let shown = match (held.is_empty(), e.fields_of(i)) {
                (true, _) => name,
                (false, None) => format!("{name}({holes})"),
                (false, Some(fields)) => format!("{name} {{ {} }}", fields.iter().map(|f| format!("{f}: {HERE}")).collect::<Vec<_>>().join(", ")),
            };
            let body = self.tree(&values, here, &case.replacen(HERE, &shown, 1));
            args.push(Arg { binds, body });
        }
        Expression::Apply(Op::Match(e.clone()), args)
    }

    /// The name of the value the rows' patterns at `k` read: the first a
    /// row binds it to, unless something else read here has that name;
    /// else a new one.
    fn name(&mut self, rows: &[Row], k: usize, around: &[E], beside: &[String]) -> String {
        let hidden = |n: &String| {
            beside.contains(n)
                || around.iter().any(|e| free(e).contains(n))
                || rows.iter().any(|r| self.outer[r.arm].contains(n) || r.bound.iter().any(|(_, e)| free(e).contains(n)))
        };
        let written = rows.iter().find_map(|r| match &r.left[k] {
            Pat::Bind(n) if !hidden(n) => Some(n.clone()),
            _ => None,
        });
        written.unwrap_or_else(|| self.new_name())
    }
    fn new_name(&mut self) -> String {
        (0..).map(|k| format!("place_{k}")).find(|n| self.taken.insert(n.clone())).expect("a name not taken yet")
    }

    /// The body of the arm a case takes, the names it binds around it. A
    /// value that reads a name bound before it here is named first.
    fn taken(&mut self, row: &Row) -> E {
        let mut bound: Vec<(String, E)> = row.bound.iter().filter(|(n, e)| *e != Expression::Name(n.clone())).cloned().collect();
        let mut first = vec![];
        for k in 1..bound.len() {
            if bound[..k].iter().any(|(n, _)| free(&bound[k].1).contains(n)) {
                let name = self.new_name();
                first.push((name.clone(), std::mem::replace(&mut bound[k].1, Expression::Name(name))));
            }
        }
        let body = self.arms[row.arm].1.clone();
        first.into_iter().chain(bound).rev().fold(body, |body, (n, v)| named(n, v, body))
    }
}

/// `r`, whose first pattern takes any value, past it: `value` bound to its
/// name, and `_` for each of the `n` things read in its place.
fn past(mut r: Row, value: &E, n: usize) -> Row {
    if let Pat::Bind(name) = &r.left[0] {
        r.bound.push((name.clone(), value.clone()));
    }
    r.left.splice(0..1, std::iter::repeat_n(Pat::Any, n));
    r
}
