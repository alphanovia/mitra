//! Partial bodies (the user's topic 2, A to F, 2026-11-30): `_` in a body
//! is some value of its type, not said which.
//!
//! ```text
//! fn who(m: Message) -> p: Person {
//!     if m.recognised { Person { role: _ } } else { Person { role: Role::Stranger } }
//! }
//! ```
//!
//! Each `_` is made a call of an opaque function of all the inputs of
//! its function, `who._1(m)`: the same inputs give the same value (B),
//! and every reading of an opaque result reads it: a claim holds when it
//! holds whatever the hole gives (C). A row of the function, or a
//! `given` of it in a caller's row, holds when some values of the holes
//! give it (D, E): read on symbolic runs, each hole an unknown.

use crate::expression::{eval, Arg, Expression, Fault};
use crate::model::{Function, Model};
use crate::simulation::{Calls, Exact, Op, Type, Undefined, Value};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Whether `name` is the function a hole was made: `who._1`.
pub fn is_hole(name: &str) -> bool {
    name.rsplit_once("._")
        .is_some_and(|(_, k)| !k.is_empty() && k.chars().all(|c| c.is_ascii_digit()))
}

/// The function a hole was made in: `Identity::who` of `Identity::who._1`.
pub fn hole_of(name: &str) -> Option<&str> {
    is_hole(name).then(|| name.rsplit_once("._").map(|(f, _)| f)).flatten()
}

/// Whether `e` has a `_` in it.
pub fn has_hole(e: &Expression<Op>) -> bool {
    match e {
        Expression::Name(_) => false,
        Expression::Apply(Op::Hole(_), _) => true,
        Expression::Apply(_, args) => args.iter().any(|a| has_hole(&a.body)),
    }
}

/// Each `_` of each body made a call of an opaque function of the
/// function's inputs, `who._1(m)`, of the type where it goes.
pub fn settle_holes(model: &mut Model) {
    for part in &mut model.parts {
        let mut made = vec![];
        for f in &mut part.functions {
            let Some(body) = &f.body else { continue };
            if !has_hole(body) {
                continue;
            }
            // Its inputs a hole reads: all but those that are functions.
            let inputs: Vec<(String, Type)> = f
                .takes
                .iter()
                .filter(|(_, t)| !matches!(t, Type::Fn(..)))
                .cloned()
                .collect();
            let mut k = 0;
            let mut holes = vec![];
            let mut body = filled(body, &part.name, &f.name, &inputs, &[], &mut k, &mut holes);
            // An input a `let` shadows where a hole is: read before it.
            for (n, _) in inputs.iter().rev() {
                let apart = format!("{n}#input");
                if reads(&body, &apart) {
                    body = Expression::Apply(
                        Op::Let,
                        vec![
                            Arg { binds: vec![], body: Expression::Name(n.clone()) },
                            Arg { binds: vec![apart], body },
                        ],
                    );
                }
            }
            f.body = Some(body);
            for (k, t) in holes {
                made.push(Function {
                    name: format!("{}._{k}", f.name),
                    params: f.params.clone(),
                    contracts: f.contracts.clone(),
                    fn_inputs: vec![],
                    takes: inputs.clone(),
                    gives: ("v".to_string(), t),
                    body: None,
                    examples: vec![],
                    claims: vec![],
                    rules: vec![],
                    ranges: Default::default(),
                    steps: None,
                });
            }
        }
        part.functions.extend(made);
    }
}

/// `e` with each `_` the call of its own hole, numbered from 1 in the
/// order written. `bound` are the names bound around it, which shadow
/// an input of that name: a hole reads the inputs only.
fn filled(
    e: &Expression<Op>,
    part: &str,
    f: &str,
    inputs: &[(String, Type)],
    bound: &[String],
    k: &mut usize,
    holes: &mut Vec<(usize, Type)>,
) -> Expression<Op> {
    let Expression::Apply(op, args) = e else { return e.clone() };
    if let Op::Hole(t) = op {
        *k += 1;
        holes.push((*k, t.clone()));
        // An input shadowed here is read through a name no one binds.
        let given = inputs
            .iter()
            .map(|(n, _)| Arg {
                binds: vec![],
                body: match bound.contains(n) {
                    false => Expression::Name(n.clone()),
                    true => Expression::Name(format!("{n}#input")),
                },
            })
            .collect();
        return Expression::Apply(Op::Call(format!("{part}::{f}._{k}"), Default::default()), given);
    }
    Expression::Apply(
        op.clone(),
        args.iter()
            .map(|a| {
                let mut inner = bound.to_vec();
                inner.extend(a.binds.iter().cloned());
                Arg {
                    binds: a.binds.clone(),
                    body: filled(&a.body, part, f, inputs, &inner, k, holes),
                }
            })
            .collect(),
    )
}

/// Whether some values of the holes give `v`.
#[derive(Clone, Debug, PartialEq)]
pub enum Fit {
    /// A run gives it.
    Fits,
    /// No run gives it: every run was read, none sampled.
    Never(String),
    /// Not decided: why.
    Unknown(String),
}

/// Whether `f` at `args` can give `v`, its holes unknown, on symbolic
/// runs (D and E).
pub fn fit(calls: &Arc<Calls>, f: &str, args: &[Value], v: &Value, settings: &crate::symbolic::Settings) -> Fit {
    let (call, inputs) = crate::simulation::call_at(f, args);
    let explored = crate::symbolic::explore(calls, &vec![], settings, &|exact: &Exact, _| {
        let exact = Exact {
            calls: calls.clone(),
            log: Default::default(),
            run: exact.run.clone(),
        };
        eval(&exact, &inputs, &call)
    });
    let mut sampled = explored.cut || !explored.stuck.is_empty();
    let mut gave = vec![];
    for p in &explored.paths {
        if p.excluded.is_some() {
            continue;
        }
        sampled |= p.sampled;
        match &p.outcome {
            Ok(w) => {
                let w = explored.filled(p, w);
                if fits(&w, v) {
                    return Fit::Fits;
                }
                gave.push(crate::print::value(&w));
            }
            Err(Fault::Op(Undefined::Unknown(g))) => return Fit::Unknown(format!("no value for `{g}`")),
            Err(_) => {}
        }
    }
    gave.dedup();
    let shown = match gave.is_empty() {
        true => "no value".to_string(),
        false => gave.join(" or "),
    };
    match sampled {
        true => Fit::Unknown(format!("no run tried gives it (some values were only sampled); runs gave {shown}")),
        false => Fit::Never(shown),
    }
}

/// `w`, a run's value with unknowns in it, could be `v`: an unknown is
/// any value; `_` in `v` too.
fn fits(w: &Value, v: &Value) -> bool {
    match (w, v) {
        (Value::Unknown(_), _) | (_, Value::Any(_)) => true,
        (Value::Variant(e, i, xs), Value::Variant(f, j, ys)) => {
            e.name == f.name && i == j && xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| fits(x, y))
        }
        (Value::Seq(_, xs), Value::Seq(_, ys)) => xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| fits(x, y)),
        (Value::Record(r, xs), Value::Record(s, ys)) => {
            r.name == s.name && xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| fits(x, y))
        }
        (Value::Partial(r, xs), Value::Record(s, ys)) => {
            r.name == s.name && xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| x.as_ref().is_none_or(|x| fits(x, y)))
        }
        (Value::Record(r, xs), Value::Partial(s, ys)) => {
            r.name == s.name && xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| y.as_ref().is_none_or(|y| fits(x, y)))
        }
        (Value::Partial(r, xs), Value::Partial(s, ys)) => {
            r.name == s.name
                && xs.len() == ys.len()
                && xs.iter().zip(ys).all(|(x, y)| match (x, y) {
                    (Some(x), Some(y)) => fits(x, y),
                    _ => true,
                })
        }
        _ => crate::simulation::same(w, v).unwrap_or(true),
    }
}

/// Whether `e` reads the name `n`.
fn reads(e: &Expression<Op>, n: &str) -> bool {
    match e {
        Expression::Name(m) => m == n,
        Expression::Apply(_, args) => args.iter().any(|a| reads(&a.body, n)),
    }
}

/// Each function with a partial body, by path.
pub fn partial(model: &Model) -> BTreeSet<String> {
    model
        .parts
        .iter()
        .flat_map(|p| {
            p.functions
                .iter()
                .filter(|f| is_hole(&f.name))
                .filter_map(move |f| hole_of(&f.name).map(|g| format!("{}::{g}", p.name)))
        })
        .collect()
}

/// Whether `e` calls a hole, `who._1(m)`: a partial body.
pub fn calls_hole(e: &Expression<Op>) -> bool {
    match e {
        Expression::Name(_) => false,
        Expression::Apply(Op::Call(f, _), _) if is_hole(f) => true,
        Expression::Apply(_, args) => args.iter().any(|a| calls_hole(&a.body)),
    }
}

/// What a claim of a partial body is, read on symbolic runs with its
/// inputs free and its holes unknown (C).
#[derive(Clone, Debug, PartialEq)]
pub enum Read {
    /// True on every run, none sampled: whatever the holes give.
    Holds,
    /// False where the holes give these: it rests on what they give.
    Rests(String),
    /// Not decided.
    Unknown,
}

/// `holds` over `takes`, each input free and each hole unknown.
pub fn read_claim(calls: &Arc<Calls>, takes: &[(String, Type)], holds: &Expression<Op>, settings: &crate::symbolic::Settings) -> Read {
    let explored = crate::symbolic::explore(calls, &takes.to_vec(), settings, &|exact: &Exact, inputs| {
        let exact = Exact {
            calls: calls.clone(),
            log: Default::default(),
            run: exact.run.clone(),
        };
        eval(&exact, inputs, holds)
    });
    let mut all = !explored.cut && explored.stuck.is_empty();
    for p in &explored.paths {
        if p.excluded.is_some() {
            continue;
        }
        match &p.outcome {
            Ok(Value::Truth(true)) => all &= !p.sampled,
            Ok(Value::Truth(false)) => {
                let condition = explored.condition(p);
                let said: Vec<&String> = condition.iter().filter(|c| c.contains("._")).collect();
                if !said.is_empty() {
                    let shown: Vec<String> = said.iter().map(|c| c.to_string()).collect();
                    return Read::Rests(shown.join(", "));
                }
                return Read::Unknown;
            }
            _ => all = false,
        }
    }
    match all {
        true => Read::Holds,
        false => Read::Unknown,
    }
}
