//! Two readings on symbolic runs (dry run, `exp`): the model checker,
//! `mitra mc`, and the invariant search, `mitra search`.
//!
//! The model checker runs each function with a body on its inputs left
//! free, the results of functions with no body unknown (`symbolic`), and
//! reads each of its claims on every path. A claim false on a path the
//! claims of the functions with no body allow is a finding (A024), with
//! the path written as an example row. With `--step`, it runs a function
//! `step(s, e) -> s` over a sequence of free events instead, a few steps
//! deep, and reads its claims at each step.
//!
//! The invariant search runs the examples of the model, each with the
//! given inputs, its `given`s dropped, so that every opaque result is
//! unknown. On each path it reads the claims of every function with a
//! body the run passes through. A path on which one breaks, and which no
//! claim of a function with no body rules out, says a condition the
//! claim needs of the opaque results that nothing promises (A025): a
//! missing promise. It does not guess invariants from the rows' values.

use crate::catalogue::{Finding, A024, A025};
use crate::expression::{eval, Arg, Expression, Fault};
use crate::model::{calls, Function, Index, Model, Path};
use crate::print;
use crate::simulation::{Calls, Exact, Op, Type, Undefined, Value};
use crate::symbolic::{explore, Explored, Free};
use num_bigint::BigInt;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// How far the two readings look: each a setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub symbolic: crate::symbolic::Settings,
    /// The most conditions shown for one claim; the others are counted.
    pub shown: usize,
    /// How many steps `mc --step` runs a step function (`[symbolic] depth`).
    pub steps: usize,
    /// When a claim breaks at every sample of one number, `search` tries
    /// ±4, ±8… up to ±2^reach for a value it holds at.
    pub reach: usize,
    pub budget: crate::simulation::Budget,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            symbolic: Default::default(),
            shown: 3,
            steps: 3,
            reach: 64,
            budget: Default::default(),
        }
    }
}

/// What a claim came to over every path read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// True on every path, none of them sampled, the exploration whole.
    Holds,
    /// True on every path read, but some took a sample of a number or a
    /// text, or the budget of runs was reached: not shown.
    HoldsOnRead { paths: usize, why: String },
    /// False on a path the promises allow.
    Fails,
    /// No path read gave it a value.
    Unknown { why: String },
}

/// One claim's outcome.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub at: Path,
    pub claim: String,
    pub verdict: Verdict,
    /// The paths read, and those the promises ruled out.
    pub paths: usize,
    pub excluded: usize,
    /// Whether every path that breaks the claim read a result of a
    /// function with no body: the break may be one its promises rule out,
    /// once stated (`mitra generate` tests it on the code, and asks).
    pub through_opaque: bool,
}

/// What a reading found.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub outcomes: Vec<Outcome>,
    pub findings: Vec<Finding>,
    /// Runs made, splits included; paths ended.
    pub runs: usize,
    /// Each case of a function read: a way through its own `if`s and
    /// `match`es, with a row that takes it.
    pub cases: Vec<Case>,
    /// For each function read, whether its cases are all of them (no
    /// budget cut), and whether some path took a sample number, text or
    /// length: a case its other values would take may not be read.
    pub whole: BTreeMap<Path, (bool, bool)>,
}

/// A case of a function: the way it took through its own `if`s and
/// `match`es (an `if` 0 then, 1 else; a `match` 2 + its arm), and an
/// example row that takes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    pub at: Path,
    pub way: Vec<u32>,
    pub row: String,
}

/// Evaluate `holds` of `f` at a run, the body traced when it reads calls.
/// The claims of the records `f` takes, each read of its input:
/// `let self = x; claim`.
fn input_claims(index: &crate::model::Index, f: &Function) -> Vec<Expression<Op>> {
    let mut out = vec![];
    for (n, t) in &f.takes {
        let crate::simulation::Type::Record(r) = t else { continue };
        let Some(record) = index.records.get(r.name.as_str()) else { continue };
        for c in &record.claims {
            out.push(Expression::Apply(
                Op::Let,
                vec![
                    Arg { binds: vec![], body: Expression::Name(n.clone()) },
                    Arg { binds: vec!["self".to_string()], body: c.holds.clone() },
                ],
            ));
        }
    }
    out
}

/// `claim`, read only where every one of `given` holds:
/// `if given { claim } else { true }`.
fn assuming(given: &[Expression<Op>], claim: Expression<Op>) -> Expression<Op> {
    given.iter().rev().fold(claim, |claim, g| {
        Expression::Apply(
            Op::If,
            vec![
                Arg { binds: vec![], body: g.clone() },
                Arg { binds: vec![], body: claim },
                Arg { binds: vec![], body: Expression::Apply(Op::Truth(true), vec![]) },
            ],
        )
    })
}

fn claim_of(f: &Function, body: &Expression<Op>, holds: &Expression<Op>) -> Expression<Op> {
    let run = match crate::symbolic::reads_trace(holds) {
        true => Expression::Apply(
            Op::Traced,
            vec![Arg {
                binds: vec![],
                body: body.clone(),
            }],
        ),
        false => body.clone(),
    };
    Expression::Apply(
        Op::Let,
        vec![
            Arg {
                binds: vec![],
                body: run,
            },
            Arg {
                binds: vec![f.gives.0.clone()],
                body: holds.clone(),
            },
        ],
    )
}

/// What a claim gave on one path.
#[derive(Clone, Debug, PartialEq)]
pub enum Read {
    True,
    False(Option<Value>),
    NoValue(String),
}

fn read_of(outcome: Result<Value, Fault<Undefined>>) -> Result<Read, u32> {
    match outcome {
        Ok(Value::Truth(true)) => Ok(Read::True),
        Ok(Value::Truth(false)) => Ok(Read::False(None)),
        Err(Fault::Op(Undefined::Split(id))) => Err(id),
        Err(Fault::Op(Undefined::Unknown(g))) => Ok(Read::NoValue(format!("no value for `{g}`"))),
        Err(Fault::Op(Undefined::Budget(why) | Undefined::Ambiguous(why))) => Ok(Read::NoValue(why)),
        Err(Fault::Op(e @ Undefined::EndlessRepeat { .. })) => Ok(Read::NoValue(e.endless(None).unwrap_or_default())),
        // Not read: a name it has no value for, or of another type.
        Err(Fault::Stuck) => Ok(Read::NoValue("it cannot be read here".to_string())),
        // Another fault: a claim with no value does not hold.
        Err(_) => Ok(Read::False(None)),
        Ok(v) => Ok(Read::False(Some(v))),
    }
}

/// The model checker: each function with a body and claims, its inputs
/// free.
pub fn mc(model: &Model, settings: &Settings, only: Option<&str>) -> Report {
    let Ok(library) = calls(model) else {
        return Report::default();
    };
    let library = Arc::new(library.budget(settings.budget));
    let index = crate::model::Index::of(model);
    let mut report = Report::default();
    for part in &model.parts {
        if part.file.as_deref().is_some_and(|f| f.starts_with("std/")) {
            continue;
        }
        for f in &part.functions {
            let at = Path::to(&[&part.name, &f.name]);
            if only.is_some_and(|o| o != at.to_string()) {
                continue;
            }
            let Some(body) = &f.body else { continue };
            if f.claims.is_empty() {
                continue;
            }
            // A step function: its claims are read over steps from its
            // start, not on one call.
            if let Some(start) = &f.steps {
                match mc_steps(model, settings, &at.to_string(), Some(start)) {
                    Ok(r) => {
                        report.outcomes.extend(r.outcomes);
                        report.findings.extend(r.findings);
                        report.runs += r.runs;
                    }
                    Err(why) => report.outcomes.extend(f.claims.iter().map(|c| Outcome {
                        at: at.clone(),
                        claim: c.name.clone(),
                        verdict: Verdict::Unknown { why: why.clone() },
                        paths: 0,
                        excluded: 0,
                        through_opaque: false,
                    })),
                }
                continue;
            }
            let free: Free = f.takes.clone();
            // What it is given keeps its record's claims: they are
            // checked where a value is made (finding 10b), so a path
            // whose input breaks one is no path of the model.
            let inputs_claims = input_claims(&index, f);
            // `by invariant n`: `n` is the loop's, not read here.
            let claims: Vec<(String, Expression<Op>)> = f
                .claims
                .iter()
                .filter(|c| c.invariant.as_ref().is_none_or(|i| i.turns.is_none()))
                .map(|c| (c.name.clone(), assuming(&inputs_claims, claim_of(f, body, &c.holds))))
                .collect();
            if claims.is_empty() {
                continue;
            }
            let call = Expression::Apply(
                Op::Call(at.to_string(), crate::simulation::Site::default()),
                f.takes.iter().map(|(n, _)| Arg { binds: vec![], body: Expression::Name(n.clone()) }).collect(),
            );
            check_claims(&library, &at, &free, &claims, Some(&call), settings, &mut report, |inputs, path, ex| {
                row_for(ex, path, &at, &free, inputs)
            });
        }
    }
    report
}

/// The model checker over steps: `step(s, e) -> s` from `init()`, or a
/// free state, over `settings.steps` free events; its claims read at
/// each step.
pub fn mc_steps(model: &Model, settings: &Settings, step: &str, init: Option<&str>) -> Result<Report, String> {
    let index = Index::of(model);
    let f = index.functions.get(step).ok_or(format!("`{step}` is no function of the model"))?;
    let body = f.body.as_ref().ok_or(format!("`{step}` has no body to run"))?;
    let [(s_name, s_type), (e_name, e_type)] = f.takes.as_slice() else {
        return Err(format!("`{step}` takes a state and an event: two inputs"));
    };
    if f.gives.1 != *s_type {
        return Err(format!("`{step}` gives another type than the state it takes"));
    }
    let library = Arc::new(calls(model).map_err(|_| "the model's functions are not well formed".to_string())?.budget(settings.budget));
    let mut free: Free = (1..=settings.steps).map(|k| (format!("{e_name}{k}"), e_type.clone())).collect();
    let start = match init {
        Some(g) => {
            let gf = index.functions.get(g).ok_or(format!("`{g}` is no function of the model"))?;
            if !gf.takes.is_empty() || gf.gives.1 != *s_type {
                return Err(format!("`{g}` takes nothing and gives the state"));
            }
            Expression::Apply(Op::Call(g.to_string(), crate::simulation::Site::default()), vec![])
        }
        None => {
            free.insert(0, (format!("{s_name}0"), s_type.clone()));
            Expression::Name(format!("{s_name}0"))
        }
    };
    // Each claim, read after each step: step k's state from step k - 1's.
    let mut claims = Vec::new();
    for c in &f.claims {
        let mut state = start.clone();
        let mut conj: Option<Expression<Op>> = None;
        for k in 1..=settings.steps {
            let call = Expression::Apply(
                Op::Call(step.to_string(), crate::simulation::Site::default()),
                vec![
                    Arg { binds: vec![], body: state.clone() },
                    Arg { binds: vec![], body: Expression::Name(format!("{e_name}{k}")) },
                ],
            );
            let lets = |inner: Expression<Op>| {
                Expression::Apply(
                    Op::Let,
                    vec![
                        Arg { binds: vec![], body: state.clone() },
                        Arg {
                            binds: vec![s_name.clone()],
                            body: Expression::Apply(
                                Op::Let,
                                vec![
                                    Arg { binds: vec![], body: Expression::Name(format!("{e_name}{k}")) },
                                    Arg { binds: vec![e_name.clone()], body: inner },
                                ],
                            ),
                        },
                    ],
                )
            };
            let here = lets(claim_of(f, body, &c.holds));
            conj = Some(match conj {
                None => here,
                Some(before) => Expression::Apply(
                    Op::And,
                    vec![Arg { binds: vec![], body: before }, Arg { binds: vec![], body: here }],
                ),
            });
            state = call;
        }
        if let Some(e) = conj {
            claims.push((c.name.clone(), e));
        }
    }
    let at = Path::to(&step.split("::").collect::<Vec<_>>());
    let mut report = Report::default();
    let shown_free = free.clone();
    check_claims(&library, &at, &free, &claims, None, settings, &mut report, |inputs, path, ex| {
        let mut said: Vec<String> = ex
            .givens(path)
            .iter()
            .map(|(g, args, v)| {
                let args: Vec<String> = args.iter().map(|a| witness_text(a)).collect();
                format!("{g}({}) -> {}", args.join(", "), witness_text(v))
            })
            .collect();
        let events: Vec<String> = ex
            .inputs(path, &shown_free)
            .iter()
            .map(|(n, v)| format!("{n} = {}", witness_text(v)))
            .collect();
        let _ = inputs;
        said.sort();
        said.dedup();
        format!(
            "the steps: {}{}",
            events.join(", "),
            match said.is_empty() {
                true => String::new(),
                false => format!("; given {}", said.join(", ")),
            }
        )
    });
    Ok(report)
}

/// Each claim over every path of `free`, in one exploration: a claim
/// that needs a split splits the run for all.
#[allow(clippy::too_many_arguments)]
fn check_claims(
    library: &Arc<Calls>,
    at: &Path,
    free: &Free,
    claims: &[(String, Expression<Op>)],
    call: Option<&Expression<Op>>,
    settings: &Settings,
    report: &mut Report,
    row: impl Fn(&BTreeMap<String, Value>, &crate::symbolic::Path<Reads>, &Explored<Reads>) -> String,
) {
    let explored = explore(library, free, &settings.symbolic, &|exact, inputs| {
        // What the run gives, for the row; then each claim.
        let gave = match call {
            Some(call) => match eval(exact, inputs, call) {
                Ok(v) => Some(v),
                Err(Fault::Op(Undefined::Split(id))) => return Err(Fault::Op(Undefined::Split(id))),
                Err(_) => None,
            },
            None => None,
        };
        // The way the function took through its own `if`s and `match`es:
        // the case this path is of (the user's D).
        let own = exact.log.own_path();
        let mut here = Vec::new();
        for (_, e) in claims {
            // Each claim a run of its own, its calls kept.
            let exact = Exact {
                calls: library.clone(),
                log: crate::simulation::Log::kept(),
                run: exact.run.clone(),
            };
            match read_of(eval(&exact, inputs, e)) {
                Ok(r) => here.push(r),
                Err(id) => return Err(Fault::Op(Undefined::Split(id))),
            }
        }
        Ok((here, gave, own))
    });
    report.runs += explored.paths.len();
    // Each case the function took, once, with the first row that took it.
    if call.is_some() {
        let mut seen: BTreeSet<Vec<u32>> = BTreeSet::new();
        for p in &explored.paths {
            let Ok((_, _, own)) = &p.outcome else { continue };
            if p.excluded.is_some() || !seen.insert(own.clone()) {
                continue;
            }
            report.cases.push(Case {
                at: at.clone(),
                way: own.clone(),
                row: row(&BTreeMap::new(), p, &explored),
            });
        }
        report.whole.insert(at.clone(), (!explored.cut, explored.paths.iter().any(|p| p.sampled)));
    }
    let ended: Vec<(&crate::symbolic::Path<Reads>, &Vec<Read>)> = explored
        .paths
        .iter()
        .filter_map(|p| p.outcome.as_ref().ok().map(|r| (p, &r.0)))
        .collect();
    // Paths ruled out before they ended (pruned), counted with the rest.
    let pruned: Vec<&String> = explored
        .paths
        .iter()
        .filter(|p| p.outcome.is_err())
        .filter_map(|p| p.excluded.as_ref())
        .collect();
    for (k, (name, _)) in claims.iter().enumerate() {
        let mut fails: Vec<&crate::symbolic::Path<Reads>> = Vec::new();
        let (mut paths, mut excluded, mut sampled, mut none) = (0, 0, false, None);
        let mut by: BTreeMap<String, usize> = BTreeMap::new();
        for why in &pruned {
            excluded += 1;
            *by.entry((*why).clone()).or_default() += 1;
        }
        for (p, r) in &ended {
            if let Some(why) = &p.excluded {
                excluded += 1;
                *by.entry(why.clone()).or_default() += 1;
                continue;
            }
            paths += 1;
            sampled |= p.sampled;
            match &r[k] {
                Read::True => {}
                Read::False(_) => fails.push(p),
                Read::NoValue(why) => _ = none.get_or_insert(why.clone()),
            }
        }
        let verdict = if !fails.is_empty() {
            Verdict::Fails
        } else if let Some(why) = none {
            Verdict::Unknown { why }
        } else if paths == 0 {
            Verdict::Unknown {
                why: format!("no path the promises allow, of {excluded}: {}", ruled(&by)),
            }
        } else if sampled || explored.cut || !explored.stuck.is_empty() {
            let why = match (explored.cut, sampled) {
                (true, _) => format!("the budget of {} runs was reached", settings.symbolic.runs),
                (false, true) => "some paths took sample numbers, texts or lengths".to_string(),
                _ => format!("no case of {}", explored.stuck.join(", ")),
            };
            Verdict::HoldsOnRead { paths, why }
        } else {
            Verdict::Holds
        };
        if let Some(p) = fails.first() {
            let inputs: BTreeMap<String, Value> = BTreeMap::new();
            report.findings.push(Finding {
                code: A024,
                at: at.clone(),
                message: format!(
                    "claim `{name}` is false on {} of {paths} paths; the first: {}",
                    fails.len(),
                    row(&inputs, p, &explored)
                ),
            });
        }
        report.outcomes.push(Outcome {
            at: at.clone(),
            claim: name.clone(),
            verdict,
            paths,
            excluded,
            through_opaque: !fails.is_empty() && fails.iter().all(|p| !explored.givens(p).is_empty()),
        });
    }
}

/// Why paths were ruled out, the most first.
fn ruled(by: &BTreeMap<String, usize>) -> String {
    let mut by: Vec<(&String, &usize)> = by.iter().collect();
    by.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let shown: Vec<String> = by.iter().take(3).map(|(w, n)| format!("{w} on {n}")).collect();
    shown.join(", ")
}

/// A path as an example row of the model: `given … when f(…) then …`.
fn row_for(ex: &Explored<Reads>, path: &crate::symbolic::Path<Reads>, at: &Path, free: &Free, _inputs: &BTreeMap<String, Value>) -> String {
    let mut given: Vec<String> = ex
        .givens(path)
        .iter()
        .map(|(g, args, v)| {
            let args: Vec<String> = args.iter().map(witness_text).collect();
            format!("{g}({}) -> {}", args.join(", "), witness_text(v))
        })
        .collect();
    given.dedup();
    let args: Vec<String> = ex.inputs(path, free).iter().map(|(_, v)| witness_text(v)).collect();
    let given = match given.is_empty() {
        true => String::new(),
        false => format!("given {} ", given.join(", ")),
    };
    let then = match &path.outcome {
        Ok((_, Some(v), _)) => format!(" then {}", witness_text(&ex.filled(path, v))),
        _ => " (it gives no value)".to_string(),
    };
    format!("{given}when {at}({}){then}", args.join(", "))
}

/// What a path read of each claim, and what the run gave.
pub type Reads = (Vec<Read>, Option<Value>, Vec<u32>);

/// A value of a row: what the path did not read written as `_`, which a
/// row reads as any value.
fn witness_text(v: &Value) -> String {
    print::value(v)
}

/// An example of the model: where it is, the function `when` calls,
/// its inputs, and its world.
type Row = (Path, String, Vec<Value>, crate::model::Given);

/// Every example of the model with its inputs known: each function's,
/// then the model's own, end to end.
fn rows_of(model: &Model, index: &Index) -> Vec<Row> {
    let mut rows: Vec<(Path, String, Vec<Value>, crate::model::Given)> = Vec::new();
    for part in &model.parts {
        if part.file.as_deref().is_some_and(|f| f.starts_with("std/")) {
            continue;
        }
        for f in &part.functions {
            if f.body.is_none() {
                continue;
            }
            let at = Path::to(&[&part.name, &f.name]);
            for (i, e) in f.examples.iter().enumerate() {
                if e.takes.iter().all(crate::simulation::known) {
                    rows.push((at.then(&format!("example {i}")), at.to_string(), e.takes.clone(), e.given.clone()));
                }
            }
        }
    }
    for (i, e) in model.examples.iter().enumerate() {
        let Some((f, args, _)) = &e.when else {
            // Read once settled: its inputs as ports of one function.
            let mut by: BTreeMap<String, Vec<(String, Value)>> = BTreeMap::new();
            for (p, v) in &e.inputs {
                let names = p.to_string();
                if let Some((f, n)) = names.rsplit_once("::") {
                    by.entry(f.to_string()).or_default().push((n.to_string(), v.clone()));
                }
            }
            for (f, named) in by {
                let Some(function) = index.functions.get(f.as_str()) else { continue };
                let args: Option<Vec<Value>> = function
                    .takes
                    .iter()
                    .map(|(n, _)| named.iter().find(|(m, _)| m == n).map(|(_, v)| v.clone()))
                    .collect();
                if let Some(args) = args {
                    rows.push((Path::to(&["examples", &i.to_string()]), f, args, e.given.clone()));
                }
            }
            continue;
        };
        rows.push((Path::to(&["examples", &i.to_string()]), f.to_string(), args.clone(), e.given.clone()));
    }
    rows
}

/// One example run, its calls kept: what `mitra trace` shows.
#[derive(Clone, Debug)]
pub struct Traced {
    /// Where the example is: `Shop::total::example 0`, `examples::2`.
    pub row: String,
    pub f: String,
    pub args: Vec<Value>,
    /// What the run gave, or why it gave no value.
    pub gave: Result<Value, String>,
    pub calls: Vec<crate::simulation::Logged>,
}

/// The examples of the model run with their `given`s, each call kept;
/// only those of `only` (a function's path, its own examples, and the
/// model's examples that call it) when given.
pub fn traces(model: &Model, settings: &Settings, only: Option<&str>) -> Vec<Traced> {
    let Ok(library) = calls(model) else {
        return vec![];
    };
    let index = Index::of(model);
    let library = library.budget(settings.budget);
    let mut out = Vec::new();
    for (at, f, args, given) in rows_of(model, &index) {
        if only.is_some_and(|o| o != f) {
            continue;
        }
        let mut world = library.clone();
        for (g, a, v) in &given.0 {
            world = world.given_any(g, a.clone(), v.clone()).unwrap_or_else(|same| same);
        }
        let exact = Exact { calls: Arc::new(world), log: crate::simulation::Log::kept(), run: Default::default() };
        let call = Expression::Apply(
            Op::Call(f.clone(), crate::simulation::Site::default()),
            (0..args.len()).map(|k| Arg { binds: vec![], body: Expression::Name(format!("#{k}")) }).collect(),
        );
        let inputs: BTreeMap<String, Value> =
            args.iter().enumerate().map(|(k, v)| (format!("#{k}"), v.clone())).collect();
        let gave = eval(&exact, &inputs, &call).map_err(|e| crate::simulation::fault_said(&e));
        out.push(Traced { row: at.to_string(), f, args, gave, calls: exact.log.trace() });
    }
    out
}

/// A trace as a person reads it: a line a call, in the order the calls
/// began, each indented under the call that made it, with what it was
/// given and what it gave by the names the model writes, and where it
/// is written: `site(f, Some(at))`, the place `at` in the body of `f`,
/// the call that made it; for a call no body made (the example's own),
/// `site(f, None)`, where `f` itself is written.
pub fn trace_text(model: &Model, t: &Traced, site: &dyn Fn(&str, Option<crate::simulation::Site>) -> Option<String>) -> String {
    let index = Index::of(model);
    let names = |f: &str| -> (Vec<String>, String, bool) {
        match index.functions.get(f) {
            Some(function) => (
                function.takes.iter().map(|(n, _)| n.clone()).collect(),
                function.gives.0.clone(),
                function.body.is_none(),
            ),
            None => (vec![], String::new(), false),
        }
    };
    // A value shown before is named by where (the user's T2): `= #0.m`,
    // when that is shorter than the value.
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    fn once(v: &Value, here: String, seen: &mut BTreeMap<String, String>) -> String {
        let shown = crate::print::value(v);
        match seen.get(&shown) {
            Some(first) if first.len() + 2 < shown.len() => format!("= {first}"),
            Some(_) => shown,
            None => {
                seen.insert(shown.clone(), here);
                shown
            }
        }
    }
    let mut lines: Vec<(String, Option<String>)> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for (at, c) in t.calls.iter().enumerate() {
        while let Some(&top) = open.last() {
            match t.calls[top].ended {
                Some(e) if e <= at => {
                    open.pop();
                }
                _ => break,
            }
        }
        let (takes, gives, bodiless) = names(&c.made.0);
        let args: Vec<String> = c
            .made
            .1
            .iter()
            .enumerate()
            .map(|(k, v)| match takes.get(k) {
                Some(n) => format!("{n}: {}", once(v, format!("#{at}.{n}"), &mut seen)),
                None => once(v, format!("#{at}.{k}"), &mut seen),
            })
            .collect();
        let gave = match (&c.gave, &c.fault) {
            (Some(v), _) if gives.is_empty() => once(v, format!("#{at}"), &mut seen),
            (Some(v), _) => format!("{gives}: {}", once(v, format!("#{at}.{gives}"), &mut seen)),
            (None, Some(why)) => format!("no value: {why}"),
            (None, None) => "still under way".to_string(),
        };
        let given = if bodiless { "  (given)" } else { "" };
        let indent = "   ".repeat(open.len());
        let place = match open.last() {
            Some(&caller) if c.site.line > 0 => site(&t.calls[caller].made.0, Some(c.site)),
            _ => site(&c.made.0, None),
        };
        lines.push((format!("{indent}#{at} {}({}) -> {gave}{given}", c.made.0, args.join(", ")), place));
        open.push(at);
    }
    // Where each function is, first, in a column: the calls stay a tree
    // however long their values.
    let wide = lines.iter().map(|(_, s)| s.as_ref().map_or(0, |s| s.chars().count())).max().unwrap_or(0);
    let mut text = format!("{}\n", t.row);
    for (l, s) in lines {
        let s = s.unwrap_or_default();
        text.push_str(&format!("{s:<wide$}  {l}\n"));
    }
    match &t.gave {
        Ok(v) => text.push_str(&format!("gave {}\n", once(v, String::new(), &mut seen))),
        Err(why) => text.push_str(&format!("no value: {why}\n")),
    }
    text
}

/// The invariant search over every example of the model, its `given`s
/// dropped when `free` (else kept, only what they do not give unknown).
pub fn search(model: &Model, settings: &Settings, free: bool) -> Report {
    let Ok(library) = calls(model) else {
        return Report::default();
    };
    let index = Index::of(model);
    let library = Arc::new(library.budget(settings.budget));
    let mut report = Report::default();
    let rows = rows_of(model, &index);
    // Claims of each function with a body, by path: a route claim with
    // the body run again, traced; any other read of what the call gave.
    let claims: Claims = index
        .functions
        .iter()
        .filter_map(|(p, f)| {
            let body = f.body.as_ref()?;
            let cs: Vec<(String, bool, Expression<Op>)> = f
                .claims
                .iter()
                .filter(|c| c.invariant.as_ref().is_none_or(|i| i.turns.is_none()))
                .map(|c| match crate::symbolic::reads_trace(&c.holds) {
                    true => (c.name.clone(), true, claim_of(f, body, &c.holds)),
                    false => (c.name.clone(), false, c.holds.clone()),
                })
                .collect();
            Some((p.clone(), (*f, cs)))
        })
        .collect();
    // Needs found, by claim: each condition once.
    let mut needs: BTreeMap<(String, String), (Vec<String>, BTreeSet<String>)> = BTreeMap::new();
    let mut tally: BTreeMap<(String, String), (usize, usize)> = BTreeMap::new();
    // Bounds found and checked, by claim: what is needed, on how many
    // paths it was checked, and the row.
    let mut bounds: BTreeMap<(String, String), Vec<(String, usize, String)>> = BTreeMap::new();
    let trace_rows = std::env::var("MITRA_SEARCH_TRACE").is_ok();
    for (row_at, f, args, given) in rows {
        let started = std::time::Instant::now();
        let world = match free {
            true => library.clone(),
            false => {
                let mut c = (*library).clone();
                for (g, a, v) in &given.0 {
                    c = c.given_any(g, a.clone(), v.clone()).unwrap_or_else(|same| same);
                }
                Arc::new(c)
            }
        };
        // The run itself first, then the claims of each body it passed,
        // at what each was called with: all in the one run.
        let call = Expression::Apply(
            Op::Call(f.clone(), crate::simulation::Site::default()),
            (0..args.len())
                .map(|k| Arg { binds: vec![], body: Expression::Name(format!("#{k}")) })
                .collect(),
        );
        let inputs: BTreeMap<String, Value> =
            args.iter().enumerate().map(|(k, v)| (format!("#{k}"), v.clone())).collect();
        let explored = run_row(&world, &inputs, &call, &claims, settings);
        report.runs += explored.paths.len();
        if trace_rows {
            eprintln!("{row_at} {f}: {} paths, cut {}, {:?}", explored.paths.len(), explored.cut, started.elapsed());
        }
        let ended = explored.paths.iter().filter_map(|p| p.outcome.as_ref().ok().map(|r| (p, r)));
        for (p, reads) in ended {
            for (g, name, r, ids) in reads {
                let key = (g.clone(), name.clone());
                let t = tally.entry(key.clone()).or_default();
                if p.excluded.is_some() {
                    continue;
                }
                t.0 += 1;
                if let Read::False(_) = r {
                    t.1 += 1;
                    // Said of what the claim read only (choice I4).
                    // When it read none itself (a value the body made of
                    // them), every result the path took.
                    let only = (!ids.is_empty()).then_some(ids);
                    let cond = explored.condition_of(p, only).join(", ");
                    let cond = match cond.is_empty() {
                        true => "on every path: no opaque result read".to_string(),
                        false => cond,
                    };
                    let entry = needs.entry(key).or_default();
                    if !entry.0.contains(&cond) {
                        entry.0.push(cond);
                    }
                    entry.1.insert(row_at.to_string());
                }
            }
        }
        // A number an opaque call gave, on which the claim breaks below
        // (or above) every value on which it holds: the bound between is
        // the condition, checked by running the row again with it as a
        // promise (choice I3). Only one number on the path: two would
        // need a relation.
        type Sides = BTreeMap<(String, String, String), (String, Type, Vec<BigInt>, Vec<BigInt>)>;
        let mut sides: Sides = BTreeMap::new();
        for p in explored.paths.iter().filter(|p| p.excluded.is_none()) {
            let Ok(reads) = &p.outcome else { continue };
            let numbers = explored.numbers(p);
            for (f, name, r, ids) in reads {
                let mut read: Vec<&(u32, String, String, Type, BigInt)> =
                    numbers.iter().filter(|(id, ..)| ids.contains(id)).collect();
                if read.is_empty() {
                    read = numbers.iter().collect();
                }
                let [(_, g, shown, ty, n)] = read.as_slice() else { continue };
                let e = sides
                    .entry((f.clone(), name.clone(), g.clone()))
                    .or_insert((shown.clone(), ty.clone(), vec![], vec![]));
                match r {
                    Read::True => e.3.push(n.clone()),
                    Read::False(_) => e.2.push(n.clone()),
                    Read::NoValue(_) => {}
                }
            }
        }
        for ((f, name, g), (shown, ty, failed, mut held)) in sides {
            let Some(gives) = world.get(&g).map(|c| c.gives_name().to_string()) else { continue };
            let lit = |n: BigInt| -> Option<Expression<Op>> {
                match &ty {
                    Type::Machine(m) if m.holds(&n) => Some(ap(Op::Fixed(*m, n), vec![])),
                    Type::Machine(_) => None,
                    _ => Some(ap(Op::Int(n), vec![])),
                }
            };
            let named = Expression::Name(gives.clone());
            // The claim at one value of the call, the others as they were:
            // that value its one sample, and promised.
            let at_value = |k: &BigInt| -> Option<bool> {
                let l = lit(k.clone())?;
                let only = world.promised(&g, &format!("{g}::at"), ap(Op::Equal, vec![named.clone(), l]))?;
                let mut one = settings.clone();
                one.symbolic.samples.ints = vec![k.clone()];
                let again = run_row(&Arc::new(only), &inputs, &call, &claims, &one);
                read_claim(&again, &f, &name).1
            };
            // Broken at every sample: farther values, by doubling, for
            // one it holds at (`[symbolic] reach`).
            if held.is_empty() && !failed.is_empty() {
                let mut k = BigInt::from(4);
                for _ in 2..settings.reach {
                    for v in [k.clone(), -k.clone()] {
                        if held.is_empty() && at_value(&v) == Some(true) {
                            held.push(v);
                        }
                    }
                    if !held.is_empty() {
                        break;
                    }
                    k *= 2;
                }
            }
            let (Some(lo_fail), Some(hi_fail)) = (failed.iter().min(), failed.iter().max()) else { continue };
            let (Some(lo_held), Some(hi_held)) = (held.iter().min(), held.iter().max()) else { continue };
            let (lo_fail, hi_fail, lo_held, hi_held) = (lo_fail.clone(), hi_fail.clone(), lo_held.clone(), hi_held.clone());
            // Between the last value it holds at and the first it breaks
            // at, halved until they meet (choice I3: it takes the claim
            // to break on one side only, and says so).
            let (said, holds, edge) = if hi_fail < lo_held {
                let (mut lo, mut hi) = (hi_fail.clone(), lo_held.clone());
                while &hi - &lo > BigInt::from(1) {
                    let mid: BigInt = (&lo + &hi) / 2;
                    match at_value(&mid) {
                        Some(true) => hi = mid,
                        Some(false) => lo = mid,
                        None => break,
                    }
                }
                let Some(l) = lit(hi.clone()) else { continue };
                (format!("{shown} to give at least {hi}"), ap(Op::AtMost, vec![l, named]), hi)
            } else if lo_fail > hi_held {
                let (mut lo, mut hi) = (hi_held.clone(), lo_fail.clone());
                while &hi - &lo > BigInt::from(1) {
                    let mid: BigInt = (&lo + &hi) / 2;
                    match at_value(&mid) {
                        Some(true) => lo = mid,
                        Some(false) => hi = mid,
                        None => break,
                    }
                }
                let Some(l) = lit(lo.clone()) else { continue };
                (format!("{shown} to give at most {lo}"), ap(Op::AtMost, vec![named, l]), lo)
            } else {
                continue;
            };
            // Checked with the bound promised, its edge among the samples.
            let Some(promised) = world.promised(&g, &format!("{g}::needed"), holds) else { continue };
            let mut edged = settings.clone();
            edged.symbolic.samples.ints.push(edge);
            let again = run_row(&Arc::new(promised), &inputs, &call, &claims, &edged);
            let (n, kept) = read_claim(&again, &f, &name);
            if kept == Some(true) && n > 0 {
                bounds.entry((f, name)).or_default().push((said, n, row_at.to_string()));
            }
        }
    }
    for ((g, name), (conds, rows)) in &needs {
        let shown: Vec<String> = conds.iter().take(settings.shown).map(|c| format!("not ({c})")).collect();
        let more = match conds.len() > settings.shown {
            true => format!(", and {} more", conds.len() - settings.shown),
            false => String::new(),
        };
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        if let Some(found) = bounds.get(&(g.clone(), name.clone())) {
            let said: Vec<String> = found
                .iter()
                .map(|(what, n, row)| format!("{what} (with it promised, it holds on the {n} paths of {row})"))
                .collect();
            report.findings.push(Finding {
                code: A025,
                at: Path::to(&g.split("::").collect::<Vec<_>>()).then(name),
                message: format!(
                    "{} needs {}: no claim of a function with no body says so",
                    match name.as_str() {
                        RUN => "the run".to_string(),
                        _ => format!("claim `{name}`"),
                    },
                    said.join("; and ")
                ),
            });
            continue;
        }
        report.findings.push(Finding {
            code: A025,
            at: Path::to(&g.split("::").collect::<Vec<_>>()).then(name),
            message: format!(
                "{} on the runs of {} only if {}{more}: no claim of {} says so",
                match name.as_str() {
                    RUN => "the run has a value".to_string(),
                    _ => format!("claim `{name}` holds"),
                },
                rows.join(", "),
                shown.join("; or "),
                named_in(conds)
            ),
        });
    }
    // A claim of a function with a body that no row runs is said, not
    // left out (no silent diagnostics).
    for part in &model.parts {
        if part.file.as_deref().is_some_and(|f| f.starts_with("std/")) {
            continue;
        }
        for f in part.functions.iter().filter(|f| f.body.is_some()) {
            let g = Path::to(&[&part.name, &f.name]).to_string();
            for c in &f.claims {
                if c.invariant.as_ref().is_none_or(|i| i.turns.is_none()) && !tally.contains_key(&(g.clone(), c.name.clone())) {
                    report.outcomes.push(Outcome {
                        at: Path::to(&[&part.name, &f.name]),
                        claim: c.name.clone(),
                        verdict: Verdict::Unknown {
                            why: "no example runs it: `mitra mc` reads it on free inputs".to_string(),
                        },
                        paths: 0,
                        excluded: 0,
                        through_opaque: false,
                    });
                }
            }
        }
    }
    for ((g, name), (paths, failed)) in tally {
        // `the run` is no claim: only its finding is said.
        if name == RUN {
            continue;
        }
        report.outcomes.push(Outcome {
            at: Path::to(&g.split("::").collect::<Vec<_>>()),
            claim: name,
            verdict: match failed {
                0 => Verdict::HoldsOnRead { paths, why: "the paths of the examples only".to_string() },
                _ => Verdict::Fails,
            },
            paths,
            excluded: 0,
            through_opaque: failed > 0,
        });
    }
    report
}

/// How many paths read claim `name` of `f`, and whether it held on all
/// (`None`: no path read it).
fn read_claim(ex: &Explored<RowReads>, f: &str, name: &str) -> (usize, Option<bool>) {
    let (mut n, mut broken) = (0, false);
    for p in ex.paths.iter().filter(|p| p.excluded.is_none()) {
        let Ok(reads) = &p.outcome else { continue };
        for (ff, nn, r, _) in reads {
            if ff == f && nn == name {
                match r {
                    Read::True => n += 1,
                    Read::False(_) => {
                        n += 1;
                        broken = true
                    }
                    Read::NoValue(_) => {}
                }
            }
        }
    }
    (n, (n > 0).then_some(!broken))
}

/// The functions the conditions name, each once: what a promise would
/// go on.
fn named_in(conds: &[String]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for c in conds {
        for part in c.split(", `").map(|p| p.trim_start_matches("`")) {
            if let Some(f) = part.split('(').next().filter(|f| f.contains("::") && !f.contains(' ')) {
                if !names.contains(&f) {
                    names.push(f);
                }
            }
        }
    }
    match names.as_slice() {
        [] => "a function with no body".to_string(),
        [one] => format!("`{one}`"),
        many => {
            let shown: Vec<String> = many.iter().map(|n| format!("`{n}`")).collect();
            format!("{} or {}", shown[..shown.len() - 1].join(", "), shown[shown.len() - 1])
        }
    }
}

/// The name a row's own run is read under, as a claim: no claim's name
/// can be written so.
const RUN: &str = "the run";

fn ap(op: Op, args: Vec<Expression<Op>>) -> Expression<Op> {
    Expression::Apply(op, args.into_iter().map(|body| Arg { binds: vec![], body }).collect())
}

/// Claims of each function with a body, by path: each by its name,
/// whether it reads the run's calls, and what it reads.
type Claims<'a> = BTreeMap<String, (&'a Function, Vec<(String, bool, Expression<Op>)>)>;
/// What a row's run read: each claim of each body it passed, by its
/// function and name.
type RowReads = Vec<(String, String, Read, BTreeSet<u32>)>;

/// One row run symbolically in `world`: the call first, then the claims
/// of each body it passed, at what each was called with, all in the one
/// run.
fn run_row(
    world: &Arc<Calls>,
    inputs: &BTreeMap<String, Value>,
    call: &Expression<Op>,
    claims: &Claims,
    settings: &Settings,
) -> Explored<RowReads> {
    explore(world, &vec![], &settings.symbolic, &|exact, _| {
        let outer = &exact.run;
        let ran = eval(exact, &inputs, &call);
        if let Err(Fault::Op(Undefined::Split(id))) = ran {
            return Err(Fault::Op(Undefined::Split(id)));
        }
        let mut here = Vec::new();
        // Whether the row's run gives a value at all: read as a claim of
        // its own, `the run` (a fault on a path is a condition too).
        let run_of = match call {
            Expression::Apply(Op::Call(f, _), _) => f.clone(),
            _ => String::new(),
        };
        here.push((
            run_of,
            RUN.to_string(),
            match &ran {
                Ok(_) => Read::True,
                Err(_) => Read::False(None),
            },
            BTreeSet::new(),
        ));
        let mut read: BTreeSet<(String, Vec<Value>)> = BTreeSet::new();
        for c in exact.log.trace() {
            if !c.body || !read.insert(c.made.clone()) {
                continue;
            }
            let Some((function, cs)) = claims.get(&c.made.0) else { continue };
            let mut values: BTreeMap<String, Value> =
                function.takes.iter().map(|(n, _)| n.clone()).zip(c.made.1.iter().cloned()).collect();
            let Some(gave) = &c.gave else { continue };
            values.insert(function.gives.0.clone(), gave.clone());
            for (name, routed, e) in cs {
                let exact = Exact {
                    calls: world.clone(),
                    log: match routed {
                        true => crate::simulation::Log::kept(),
                        false => Default::default(),
                    },
                    run: outer.clone(),
                };
                outer.reads_kept();
                let read = read_of(eval(&exact, &values, e));
                let ids = outer.reads_taken();
                match read {
                    Ok(r) => here.push((c.made.0.clone(), name.clone(), r, ids)),
                    Err(id) => return Err(Fault::Op(Undefined::Split(id))),
                }
            }
        }
        Ok(here)
    })
}

/// The type of what `f` gives, for a row of it.
pub fn gives(f: &Function) -> &Type {
    &f.gives.1
}
