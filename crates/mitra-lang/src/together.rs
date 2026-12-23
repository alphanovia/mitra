//! What `mitra mc` reads of a function with no body (ouivibe's 6, the
//! user's E of 2026-12-23): there is no run to check its claims on, so
//! they are read against each other, and against all else the model says
//! of the functions they call: those functions' claims, bodies, facts
//! and ranges. At a small input, is there a result that keeps them all?
//! No such result means no code can keep the model: a finding (A032).
//!
//! The search is by small cases, as Kind 2 checks that a contract can be
//! realized and Alloy looks in small scopes: a clash of claims shows, as
//! a rule, on a small input. The inputs are samples and the values the
//! claims compare them with; the results are the cases of a symbolic run
//! (`symbolic`), each split read only while a claim allows it. A number
//! is only sampled, so where no sample is allowed, linear facts decide
//! whether none can be.

use crate::catalogue::{Finding, A032};
use crate::expression::{eval, Arg, Expression, Fault};
use crate::model::{calls, Function, Index, Model, Path};
use crate::print;
use crate::search::{input_claims, Settings};
use crate::simulation::{Calls, Op, Site, Undefined, Value};
use crate::symbolic::explore;
use std::collections::BTreeSet;
use std::sync::Arc;

/// How far it looks, in runs and inputs: small on purpose.
const POINTS: usize = 24;
const FIRST_RUNS: usize = 64;
/// Calls promises make whose own promises are read (`Settings::within`).
const WITHIN: usize = 2;

/// What was read of one function with no body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    /// The model says nothing of what it gives: there is nothing to check.
    Nothing,
    /// At each of `inputs`, some result keeps every claim read, those of
    /// the functions `with` among them.
    Kept { inputs: usize, with: BTreeSet<String> },
    /// No result keeps `claims` together at `call`.
    Clash { call: String, claims: BTreeSet<String> },
    /// Not told, and why.
    Unknown { why: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Together {
    pub at: Path,
    pub said: Said,
}

impl Together {
    pub fn finding(&self) -> Option<Finding> {
        let Said::Clash { call, claims } = &self.said else { return None };
        let claims: Vec<String> = claims.iter().map(|c| format!("`{c}`")).collect();
        let message = match claims.as_slice() {
            [one] => format!("nothing `{call}` can give keeps {one}"),
            all => format!("nothing `{call}` can give keeps these together: {}", all.join(", ")),
        };
        Some(Finding { code: A032, at: self.at.clone(), message })
    }
}

/// Each function of the model with no body (only `only` when given),
/// std's left out.
pub fn together(model: &Model, settings: &Settings, only: Option<&str>) -> Vec<Together> {
    let Ok(library) = calls(model) else { return vec![] };
    let library = Arc::new(library.budget(settings.budget));
    let index = Index::of(model);
    let mut all = Vec::new();
    for part in &model.parts {
        // Nor what the model makes for itself: a stand-in, a generic
        // function at one type.
        if part.file.as_deref().is_some_and(|f| f.starts_with("std/")) || part.name.contains(['<', '.']) {
            continue;
        }
        for f in part.functions.iter().filter(|f| f.body.is_none() && !f.name.contains(['<', '.'])) {
            let at = Path::to(&[&part.name, &f.name]);
            if only.is_some_and(|o| o != at.to_string()) {
                continue;
            }
            // A route claim is of a run, and it has none.
            let claimed = f.claims.iter().any(|c| !crate::symbolic::reads_trace(&c.holds));
            let said = match claimed {
                true => read(&index, &library, settings, &at.to_string(), f),
                false if f.facts.is_empty() && f.claims.is_empty() && f.rules.is_empty() => Said::Nothing,
                false => continue,
            };
            all.push(Together { at, said });
        }
    }
    all
}

/// An input to read a function at: `None`, one no value can be written
/// for (an opaque record), left free.
type Point = Vec<Option<Value>>;

fn read(index: &Index, library: &Arc<Calls>, settings: &Settings, at: &str, f: &Function) -> Said {
    let agree = crate::agree::Settings { symbolic: settings.clone(), budget: settings.budget, ..Default::default() };
    let clash = |point: &Point| crate::agree::clash(index, library, &agree, at, point);
    // Whatever it takes, first: one answer for every input.
    let free: Point = f.takes.iter().map(|_| None).collect();
    if let Some(claims) = clash(&free) {
        return Said::Clash { call: called(at, f, &free), claims };
    }
    let (mut kept, mut with, mut why) = (0, BTreeSet::new(), None);
    for point in points(library, settings, at, f) {
        let mut tried = at_point(index, library, settings, FIRST_RUNS, at, f, &point);
        if matches!(tried, Tried::Open(_)) {
            tried = at_point(index, library, settings, settings.symbolic.runs, at, f, &point);
        }
        match tried {
            Tried::Outside => {}
            Tried::Kept(more) => {
                kept += 1;
                with.extend(more);
            }
            Tried::None(claims) => return Said::Clash { call: called(at, f, &point), claims },
            Tried::Open(said) => match clash(&point) {
                Some(claims) => return Said::Clash { call: called(at, f, &point), claims },
                None => _ = why.get_or_insert(format!("`{}`: {said}", called(at, f, &point))),
            },
        }
    }
    match (why, kept) {
        (Some(why), _) => Said::Unknown { why },
        (None, 0) => Said::Unknown { why: "no input tried is one it takes".to_string() },
        (None, inputs) => Said::Kept { inputs, with },
    }
}

/// `f(3, _)`, a free input by its name.
fn called(at: &str, f: &Function, point: &Point) -> String {
    let args: Vec<String> =
        point.iter().zip(&f.takes).map(|(v, (n, _))| v.as_ref().map_or(n.clone(), print::value)).collect();
    format!("{at}({})", args.join(", "))
}

fn call(at: &str, f: &Function) -> Expression<Op> {
    let args = f.takes.iter().map(|(n, _)| Arg { binds: vec![], body: Expression::Name(n.clone()) }).collect();
    Expression::Apply(Op::Call(at.to_string(), Site::default()), args)
}

/// The inputs to read `f` at: those its claims tell apart, its facts',
/// then samples of each type.
fn points(library: &Arc<Calls>, settings: &Settings, at: &str, f: &Function) -> Vec<Point> {
    let written = |v: &Value| crate::simulation::known(v).then(|| v.clone());
    let mut symbolic = crate::symbolic::Settings { runs: FIRST_RUNS, within: 0, ..settings.symbolic.clone() };
    // The ends of its ranges: where a claim is hardest to keep.
    symbolic.samples.ints.extend(f.ranges.takes.values().flat_map(|r| [r.low.clone(), r.high.clone()]));
    let call = call(at, f);
    let told = explore(library, &f.takes, &symbolic, &|exact, inputs| eval(exact, inputs, &call));
    let sampled = explore(library, &f.takes, &symbolic, &|exact, inputs| {
        for v in inputs.values() {
            // One no case can be written for stays free.
            if let Err(e @ Fault::Op(Undefined::Split(_))) = exact.run.deep(v) {
                return Err(e);
            }
        }
        Ok(Value::Truth(true))
    });
    let mut lists: Vec<Vec<Point>> = Vec::new();
    for explored in [&told, &sampled] {
        let of = |p| explored.inputs(p, &f.takes).iter().map(|(_, v)| written(v)).collect();
        lists.push(explored.paths.iter().map(of).collect());
    }
    // One left free there for no reason but that no claim read it: the
    // samples have it at values.
    let free = |p: &Point| p.iter().map(Option::is_none).collect::<Vec<_>>();
    let always: Vec<Vec<bool>> = lists[1].iter().map(free).collect();
    if !always.is_empty() {
        lists[0].retain(|p| always.contains(&free(p)));
    }
    lists.insert(1, f.facts.iter().map(|e| e.takes.iter().map(written).collect()).collect());
    // One of each list in turn: none takes all the places.
    let mut all: Vec<Point> = Vec::new();
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    for k in 0..longest {
        for list in &lists {
            // From both ends: a list goes on from one value of its first.
            let k = if k % 2 == 0 { k / 2 } else { list.len().wrapping_sub(k / 2 + 1) };
            if let Some(p) = list.get(k).filter(|p| p.len() == f.takes.len() && !all.contains(p)) {
                all.push(p.clone());
            }
        }
    }
    all.truncate(POINTS);
    if all.is_empty() {
        all.push(f.takes.iter().map(|_| None).collect());
    }
    all
}

enum Tried {
    /// Not an input it takes: outside its range, or its record's claims.
    Outside,
    /// Some result keeps every claim read, those of other functions named.
    Kept(BTreeSet<String>),
    /// None does, every one read; the claims that rule them out.
    None(BTreeSet<String>),
    /// None tried does, others may.
    Open(String),
}

fn at_point(index: &Index, library: &Arc<Calls>, settings: &Settings, runs: usize, at: &str, f: &Function, point: &Point) -> Tried {
    let mut symbolic = crate::symbolic::Settings { runs, within: WITHIN, ..settings.symbolic.clone() };
    // A result is often near an input: those are samples too.
    for v in point.iter().flatten() {
        if let Value::Int(n) | Value::Fixed(_, n) = v {
            for k in -1..=3 {
                let near = n + k;
                if !symbolic.samples.ints.contains(&near) {
                    symbolic.samples.ints.push(near);
                }
            }
        }
    }
    let call = call(at, f);
    let takes = input_claims(index, f);
    let outside = || Fault::Op(Undefined::Outside("an input it does not take".to_string()));
    let explored = explore(library, &f.takes, &symbolic, &|exact, free| {
        let mut inputs = free.clone();
        for ((n, _), v) in f.takes.iter().zip(point) {
            if let Some(v) = v {
                inputs.insert(n.clone(), v.clone());
            }
        }
        if f.ranges.takes.iter().any(|(n, r)| inputs.get(n).and_then(|v| exact.run.known(v)).is_some_and(|v| !r.holds(&v))) {
            return Err(outside());
        }
        for c in &takes {
            match eval(exact, &inputs, c) {
                Ok(Value::Truth(false)) => return Err(outside()),
                Err(e @ Fault::Op(Undefined::Split(_))) => return Err(e),
                _ => {}
            }
        }
        eval(exact, &inputs, &call)
    });
    let (mut claims, mut taken, mut whole) = (BTreeSet::new(), false, !explored.cut && explored.stuck.is_empty());
    for p in &explored.paths {
        match (&p.excluded, &p.outcome) {
            (_, Err(Fault::Op(Undefined::Outside(_)))) => continue,
            (Some(why), _) => {
                // `why` names what rules it out: "`P::f::c` is false", or
                // "`P::f` gives `r` in 0..=9".
                whole &= !p.sampled && !why.contains("has no value");
                claims.insert(match why.split('`').collect::<Vec<_>>().as_slice() {
                    [_, f, " gives ", q, range] => format!("{f} -> {q}:{}", range.trim_start_matches(" in")),
                    [_, claim, ..] => claim.to_string(),
                    _ => why.clone(),
                });
            }
            (None, Ok(_)) => {
                let other = explored.givens(p).into_iter().map(|(g, _, _)| g).filter(|g| g != at);
                return Tried::Kept(other.collect());
            }
            (None, Err(_)) => whole = false,
        }
        taken = true;
    }
    match (taken, whole) {
        (false, true) => Tried::Outside,
        (true, true) => Tried::None(claims),
        _ if claims.is_empty() => Tried::Open("no result could be read".to_string()),
        _ => {
            let claims: Vec<String> = claims.iter().map(|c| format!("`{c}`")).collect();
            Tried::Open(format!("no result tried keeps {}", claims.join(", ")))
        }
    }
}
