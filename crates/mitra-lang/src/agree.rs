//! Agree (`docs/design/agree.md`): is the model sound on itself? With no
//! evidence, it compares what the model says twice: each function's
//! body with its claims and its facts, its facts with its claims
//! and with each other, its claims together, each contract's claim read
//! of a function that fits it. A test of an `evals` block is a function
//! with facts like any other.
//!
//! A comparison `Holds`, `Fails` at a point, or is `Unknown`. It holds
//! when `Ranges`, over all of what it reads, says surely true, or when
//! its domain is finite and every point was tried; it fails at a point
//! `Exact` confirms, or, for claims no value keeps together, by bounds or
//! at every point; else it is unknown, and says how far it looked.
//! Nothing is solved: no SMT, by your choice; points are tried up to
//! `Settings::points`. Every failure and every unknown is a finding of
//! suit `A`; nothing is dropped.
//!
//! It reads a model `check` accepts: on another, it compares nothing.

use crate::catalogue::{
    Code, Finding, Hint, A022, A023, A001, A002, A003, A004, A005, A007, A010, A011, A012, A013, A014, A015, A016, A017, A018, A019, A020, A021, A026, A027, A028, A029, A030, A031,
};
use crate::expression::{eval, Arg, Expression, Fault};
use crate::model::{calls, contract_claims, Function, Index, Model, Path};
use crate::print;
use crate::simulation::{
    matches, Bounds, Budget, Calls, Exact, Numbers, Op, Range, Ranges, Rational, Span,
    Type, Undefined, Value,
};
use num_bigint::BigInt;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// How far agree looks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// The most points `Exact` tries for one comparison, after bounds
    /// leave it open: the facts' points first, then small numbers and
    /// the constants the expressions write, and their neighbours.
    pub points: usize,
    /// The most numbers bounds cut at zero, each read below zero and
    /// above it: `x * x` is never negative on either side. `n` of them
    /// is `2^n` readings by bounds per comparison.
    pub splits: usize,
    /// How far one computation through calls may go: past it, the
    /// comparison is unknown, and says which budget it reached.
    pub budget: Budget,
    /// The longest sequence tried as a point: from `[]` up to this
    /// length (finding 3, step 2).
    pub length: usize,
    /// The tallest tree tried as a point: a tree in itself at most this
    /// many levels deep (trees, the user's go 12:33).
    pub height: usize,
    /// The most nodes a claim may grow to as agree writes the bodies of
    /// the functions it calls in place of the calls: past it, the call is
    /// kept, read by the claims of what it calls.
    pub inlined: usize,
    /// How a step function's claims are read over its steps (`steps
    /// from`): `[symbolic]`'s settings, as `mitra mc` reads them.
    pub symbolic: crate::search::Settings,
}

/// What the expressions write, worth trying as points.
struct Constants {
    numbers: Vec<Rational>,
    texts: Vec<String>,
    chars: Vec<String>,
}

/// 64 points per comparison: every row, and for one or two
/// arguments the small numbers and constants of a typical claim. 4
/// numbers cut at zero: 16 readings by bounds, enough for the squares and
/// signs of a function of a few numbers. Sequences up to 3 long: empty,
/// one value, and two or three to compare.
impl Default for Settings {
    fn default() -> Settings {
        Settings {
            points: 64,
            splits: 4,
            budget: Budget::default(),
            length: 3,
            height: 3,
            inlined: 10_000,
            symbolic: crate::search::Settings::default(),
        }
    }
}

/// What a comparison found.
#[derive(Clone, Debug, PartialEq)]
pub enum Agreement {
    Holds,
    /// At these values of what it reads, the model gives `gives` (none:
    /// a fault), and the comparison is false there. Confirmed by `Exact`.
    /// For claims no value keeps together, no point: false at all.
    Fails {
        at: Vec<(String, Value)>,
        gives: Option<Value>,
        /// Why there is no value, when there is none and it is known
        /// (N3, 2026-11-30: the reason was dropped).
        fault: Option<String>,
    },
    /// Not decided: why, and how far it looked.
    Unknown {
        why: String,
    },
    /// Not decided, because at these values an `until` came back to
    /// values it had carried: it never ends (finding 39 G). Where, and
    /// the state that came back.
    Endless {
        at: Vec<(String, Value)>,
        fault: Undefined,
    },
    /// A row of a test the claims and facts of the functions with no body
    /// it calls neither force nor refuse (the user's B, 2026-12-23): the
    /// system decides it. Why, as said after the row's name.
    Open {
        why: String,
    },
    /// A row that fails for a reason of its own (finding 39 B): its
    /// code, and why, as said after the row's name.
    Wrong {
        code: Code,
        why: String,
    },
    /// A call a row's `then` lists, which the run did not make (BDD step
    /// 2): the call as written, and the calls to functions with no body
    /// it made, in order.
    Uncalled {
        call: String,
        made: Vec<String>,
    },
}

/// A point, as findings say it: `n = 3, m = 4`, or `()`.
fn point_of(at: &[(String, Value)]) -> String {
    let shown: Vec<String> = at
        .iter()
        .map(|(n, v)| format!("{n} = {}", print::value(v)))
        .collect();
    match shown.is_empty() {
        true => "()".to_string(),
        false => shown.join(", "),
    }
}

/// What a comparison is when an `until` never ends at `at`.
fn endless(at: &[(String, Value)], e: &Undefined) -> Agreement {
    Agreement::Endless {
        at: at.to_vec(),
        fault: e.clone(),
    }
}

/// One comparison: of the item at `at`, against what, and its outcome.
#[derive(Clone, Debug, PartialEq)]
pub struct Agreed {
    pub at: Path,
    pub against: String,
    pub agreement: Agreement,
    /// What the outcome is given: the claims of functions with no body
    /// that bounds read as bounds on what they give, by path. Empty for
    /// an outcome that needs none.
    pub given: Vec<String>,
}

/// Every comparison of the model, and a finding for each that does not
/// hold.
pub fn agree(model: &Model, settings: &Settings) -> (Vec<Agreed>, Vec<Finding>) {
    let Ok(library) = calls(model) else {
        return (vec![], vec![]);
    };
    let index = Index::of(model);
    let library = library.budget(settings.budget);
    let mut reading = Reading::new(&index, Arc::new(library), settings.clone());
    for part in &model.parts {
        for (test, env, w) in &part.worlds {
            reading.worlds.insert((format!("{}::{test}", part.name), env.clone()), w.clone());
        }
    }
    for (claim, calls) in crate::model::hypotheses(model) {
        reading
            .induction
            .insert(claim, Arc::new(calls.budget(settings.budget)));
    }
    for (claim, calls) in crate::model::invariants(model) {
        reading
            .invariant
            .insert(claim, Arc::new(calls.budget(settings.budget)));
    }
    let mut agreed = Vec::new();
    for part in &model.parts {
        for f in &part.functions {
            let at = Path::to(&[&part.name, &f.name]);
            let before = agreed.len();
            // A step function's claims hold of each state its steps
            // reach from its start, not of any one call: read over steps.
            if f.steps.is_some() {
                let mut alone = f.clone();
                alone.claims.clear();
                reading.function(&at, &alone, &mut agreed);
                agreed.extend(over_steps(model, &settings.symbolic, &at));
                continue;
            }
            reading.function(&at, f, &mut agreed);
            // A function made of a generic one for its rows at some types
            // (`size<integer>`) keeps the claims for the rows: one it does
            // not decide says no more than the generic one, read at its
            // stand-in types, already says.
            if crate::generic::is_instance(&f.name) {
                let mut k = before;
                while k < agreed.len() {
                    match (&agreed[k].agreement, agreed[k].against.starts_with("claim ")) {
                        (Agreement::Unknown { .. }, true) => {
                            agreed.remove(k);
                        }
                        _ => k += 1,
                    }
                }
            }
        }
    }
    // A030: a body with no value at some inputs (an overflow, a division
    // by zero, an index past the end) that no claim of it, nor row,
    // showed (gap 30, 2026-12-19: `now - c` on i64 was found only under
    // a claim). Read as the claim that it gives a value, apart from the
    // comparisons.
    let mut undefined = Vec::new();
    for part in &model.parts {
        if part.file.as_deref().is_some_and(|f| f.starts_with("std/")) {
            continue;
        }
        for f in &part.functions {
            if f.body.is_none() || f.steps.is_some() || !f.params.is_empty() || crate::generic::is_instance(&f.name) {
                continue;
            }
            let at = Path::to(&[&part.name, &f.name]);
            let said = agreed.iter().any(|a| {
                a.at.names.starts_with(&at.names) && matches!(a.agreement, Agreement::Fails { gives: None, .. })
            });
            if said {
                continue;
            }
            let out = Expression::Name(f.gives.0.clone());
            let mut alone = f.clone();
            alone.facts.clear();
            alone.claims = vec![crate::model::Claim {
                name: "defined".to_string(),
                holds: Expression::Apply(Op::Equal, vec![plain(out.clone()), plain(out)]),
                induction: None,
                invariant: None,
            }];
            let mut read = Vec::new();
            reading.function(&at, &alone, &mut read);
            for a in read {
                // Only a fault: no value because an input is known only in
                // part (a record cut at the tallest tree tried) is no fault
                // of the body.
                if let Agreement::Fails { at: point, gives: None, fault: Some(w) } = &a.agreement {
                    let why = format!(": {w}");
                    undefined.push(Finding {
                        code: A030,
                        at: at.clone(),
                        message: format!(
                            "the body has no value at {}{why}, and no claim nor fact says so: guard the inputs, or claim what it gives so the case is read",
                            point_of(point)
                        ),
                    });
                    break;
                }
            }
        }
    }
    // Each value written in a row, against the claims of each record
    // in it (finding 10b): a row is where the world's values enter.
    for part in &model.parts {
        for f in &part.functions {
            let at = Path::to(&[&part.name, &f.name]);
            for (i, e) in f.facts.iter().enumerate() {
                let named = f.takes.iter().map(|(n, _)| n.clone()).zip(e.takes.iter());
                let gives = e.gives.iter().map(|v| (f.gives.0.clone(), v));
                let mut values: Vec<(String, &Value)> = named.chain(gives).collect();
                values.extend(world_values(&e.given, &e.effects));
                for (what, v) in values {
                    reading.row_value(&at, &format!("{}: `{what}`", e.named(i)), v, &mut agreed);
                }
            }
        }
    }
    // Each claim of a part, of no one function (the user's quantifier, G).
    for part in &model.parts {
        for c in &part.claims {
            let agreement = reading.claim(&[], &c.holds, &[]);
            let agreement = match agreement {
                Agreement::Unknown { .. } if reading.promised_calls(&c.holds) => Agreement::Holds,
                agreement => agreement,
            };
            agreed.push(Agreed {
                at: Path::to(&[&part.name]),
                against: format!("claim `{}`", c.name),
                agreement,
                given: reading.given(),
            });
        }
    }
    for c in contract_claims(model) {
        let agreement = match reading.claim(&c.over, &c.holds, &[]) {
            // Read through the function's body: as linear facts, and on
            // each side of an `if` in it (finding 46 E18).
            Agreement::Unknown { .. }
                if {
                    let read = reading.inlined(&c.holds, 0);
                    crate::linear::holds(&[], &read) || sides_hold(&[], &read)
                } =>
            {
                Agreement::Holds
            }
            agreement => agreement,
        };
        agreed.push(Agreed {
            at: c.at,
            against: CONTRACT.to_string(),
            agreement,
            given: reading.given(),
        });
    }
    let mut findings = Vec::new();
    findings.extend(static_gaps(model));
    findings.extend(undefined);
    findings.extend(reading.casts_unshown(model));
    findings.extend(laws_broken_everywhere(&agreed));
    findings.extend(
        agreed
            .iter()
            .filter(|a| !everywhere_broken(&agreed, a))
            .filter_map(finding),
    );
    findings.sort_by(|a, b| (&a.at, a.code, &a.message).cmp(&(&b.at, b.code, &b.message)));
    (agreed, findings)
}

/// The claims of the step function at `at`, each read over the steps
/// from its start, every sequence of free events `[symbolic] depth`
/// long (`mitra mc`): holds on every path, or the row it fails on.
fn over_steps(model: &Model, settings: &crate::search::Settings, at: &Path) -> Vec<Agreed> {
    use crate::search::Verdict;
    let report = crate::search::mc(model, settings, Some(&at.to_string()));
    report
        .outcomes
        .into_iter()
        .map(|o| {
            let agreement = match o.verdict {
                Verdict::Holds => Agreement::Holds,
                Verdict::HoldsOnRead { paths, why } => Agreement::Unknown {
                    why: format!("true over {} steps on the {paths} paths read, not on every one: {why}", settings.steps),
                },
                Verdict::Unknown { why } => Agreement::Unknown { why: format!("over {} steps: {why}", settings.steps) },
                Verdict::Fails => Agreement::Wrong {
                    code: crate::catalogue::A024,
                    why: report
                        .findings
                        .iter()
                        .find(|f| f.message.starts_with(&format!("claim `{}`", o.claim)))
                        .map_or_else(|| "it is false over some steps".to_string(), |f| f.message.clone()),
                },
            };
            Agreed {
                at: at.clone(),
                against: format!("claim `{}` over {} steps", o.claim, settings.steps),
                agreement,
                given: vec![],
            }
        })
        .collect()
}

/// How agree reads the model: exactly and by bounds, through its calls,
/// knowing its opaque records and what each function says.
struct Reading<'m> {
    exact: Exact,
    /// Bounds: through the library, or, for a claim shown by induction,
    /// through the library where the function says only that claim.
    ranges: std::cell::RefCell<Ranges>,
    /// For each claim shown `by induction` (`Function::Claim`'s path),
    /// the library where its function has no body and promises it: the
    /// hypothesis on its parts (trees, the user's go 12:33).
    induction: BTreeMap<String, Arc<Calls>>,
    /// For each claim `by invariant`, the library where one more
    /// function gives any value its loop carries that keeps the claim.
    invariant: BTreeMap<String, Arc<Calls>>,
    library: Arc<Calls>,
    /// The records no value of which is written. Simulation reads one as
    /// a record of no field, a single value, so bounds would find any two
    /// equal: agree reads no bounds over one, and makes none of its values.
    opaque: BTreeSet<&'m str>,
    /// Whether a value of an opaque record worth trying is one known by
    /// its name, `#a` or `#b`: where a point only shows that claims fit
    /// together. Elsewhere none is made: that two names are two values
    /// would refute a claim that calls them equal.
    naming: std::cell::Cell<bool>,
    functions: BTreeMap<String, &'m Function>,
    /// The records of the model, by name: their claims hold of each
    /// value a function of the model gives (finding 10b).
    records: BTreeMap<&'m str, &'m crate::model::Record>,
    settings: Settings,
    /// What the last outcome decided by bounds was given.
    last_given: std::cell::RefCell<Vec<String>>,
    /// How each test of an `evals` block plays each environment it
    /// names, by the test's path and the environment.
    worlds: BTreeMap<(String, String), crate::model::World>,
    /// The ranges of the names of the function read now: points are
    /// tried in them only, every one when they are few enough.
    domains: std::cell::RefCell<BTreeMap<String, Range>>,
    /// The budget a reading by bounds reached since the last claim began,
    /// said in what agree says of it (finding 24): never a silent fall
    /// back to points.
    bounds_budget: std::cell::RefCell<Option<String>>,
}

impl<'m> Reading<'m> {
    /// What the last outcome was given, taken: empty when it needed none.
    fn given(&self) -> Vec<String> {
        std::mem::take(&mut *self.last_given.borrow_mut())
    }

    /// `surely`, keeping what the bounds read was given when sure.
    fn surely_given(&self, over: &[(String, Type)], e: &Expression<Op>) -> Option<bool> {
        self.library.read();
        let sure = self.surely(over, e);
        let read = self.library.read();
        if sure.is_some() {
            *self.last_given.borrow_mut() = read.into_iter().collect();
        }
        sure
    }

    fn new(index: &Index<'m>, library: Arc<Calls>, settings: Settings) -> Reading<'m> {
        let opaque = index
            .records
            .iter()
            .filter(|(_, r)| r.fields.is_none())
            .map(|(name, _)| *name)
            // The fields a record with `..` does not state: no value.
            .chain([crate::model::REST])
            .collect();
        Reading {
            exact: Exact {
                calls: library.clone(),
                log: Default::default(),
                run: Default::default(),
            },
            ranges: std::cell::RefCell::new(Ranges {
                calls: library.clone(),
            }),
            induction: BTreeMap::new(),
            invariant: BTreeMap::new(),
            library,
            opaque,
            naming: Default::default(),
            functions: index.functions.clone(),
            records: index.records.clone(),
            settings,
            last_given: Default::default(),
            worlds: Default::default(),
            domains: Default::default(),
            bounds_budget: Default::default(),
        }
    }

    /// The model's functions, with what the environment gave in `world`
    /// read first (finding 16); as they are, in none.
    fn in_world(&self, world: &crate::model::Given) -> Exact {
        if world.0.is_empty() {
            return self.exact.clone();
        }
        let mut calls = (*self.exact.calls).clone();
        for (g, args, v) in &world.0 {
            calls = calls
                .given_any(g, args.clone(), v.clone())
                .unwrap_or_else(|same| same);
        }
        Exact {
            calls: std::sync::Arc::new(calls),
            log: Default::default(),
            run: Default::default(),
        }
    }

    /// The comparisons of one function.
    fn function(&self, at: &Path, f: &Function, agreed: &mut Vec<Agreed>) {
        let ranges = f
            .ranges
            .takes
            .iter()
            .chain(f.ranges.gives.iter().map(|(q, r)| (q, r)));
        *self.domains.borrow_mut() = ranges.map(|(n, r)| (n.clone(), r.clone())).collect();
        self.function_in(at, f, agreed);
        self.domains.borrow_mut().clear();
    }

    fn function_in(&self, at: &Path, f: &Function, agreed: &mut Vec<Agreed>) {
        let rows: Vec<Vec<(String, Value)>> = f
            .facts
            .iter()
            .map(|e| named(&f.takes, &e.takes))
            .collect();
        let mut push = |against: String, agreement| {
            agreed.push(Agreed {
                at: at.clone(),
                against,
                agreement,
                given: self.given(),
            })
        };
        // Its ranges of what it takes: a claim is read where they hold.
        // And the claims of each record it takes, of what it is given
        // (finding 10b): every value of a record enters the model where
        // they are read, so what takes one may count on them.
        let mut promised: Vec<Expression<Op>> = Vec::new();
        for (n, t) in &f.takes {
            self.promises(&Expression::Name(n.clone()), t, 0, &mut promised);
        }
        // Bounds read one value at a time: what relates two fields is
        // decided, where it can be, as linear facts.
        let linear = |agreement: Agreement, holds: &Expression<Op>| match agreement {
            Agreement::Unknown { .. }
                if !promised.is_empty() && crate::linear::holds(&promised, holds) =>
            {
                Agreement::Holds
            }
            // Each side of an `if` as a linear fact apart (finding 46 E18).
            Agreement::Unknown { .. } if sides_hold(&promised, holds) => Agreement::Holds,
            agreement => agreement,
        };
        let takes_in = conjunction(
            f.ranges
                .takes
                .iter()
                .map(|(n, r)| in_range(n, r))
                .chain(promised.iter().cloned()),
        );
        let read_in = |holds: Expression<Op>| match &takes_in {
            Some(r) => Expression::Apply(
                Op::Or,
                vec![
                    plain(Expression::Apply(Op::Not, vec![plain(r.clone())])),
                    plain(holds),
                ],
            ),
            None => holds,
        };
        if let Some(body) = &f.body {
            // Each claim, with the body read in place of what it gives.
            for c in &f.claims {
                // A route claim reads the calls of the body's run: the
                // run is traced, and what the claim calls after is not
                // of it (dry run, choice A2).
                let traced = Expression::Apply(Op::Traced, vec![plain(body.clone())]);
                let run = match crate::symbolic::reads_trace(&c.holds) {
                    true => &traced,
                    false => body,
                };
                let with_body = let_in(&f.gives.0, run, &read_in(c.holds.clone()));
                // `by invariant`: its start and a turn, each as a claim.
                let kept =
                    c.invariant
                        .as_ref()
                        .map(|_| match loop_claims(at, f, c, &self.library) {
                            Some(Loop {
                                start,
                                turn,
                                linear,
                            }) => {
                                // By bounds and points, else as linear facts.
                                let mut start_kept =
                                    self.claim(&start.0, &read_in(start.1.clone()), &rows);
                                if crate::linear::holds(&[], &self.inlined(&start.1, 0)) {
                                    start_kept = Agreement::Holds;
                                }
                                let mut turn_kept =
                                    self.by_carrier(&at.then(&c.name), &turn.0, &read_in(turn.1));
                                // Through the calls of the block too (39 H).
                                let facts: Vec<_> =
                                    linear.0.iter().map(|e| self.inlined(e, 0)).collect();
                                if crate::linear::holds(&facts, &self.inlined(&linear.1, 0)) {
                                    turn_kept = Agreement::Holds;
                                }
                                // And through what each opaque call it
                                // makes promises (finding 46 E17).
                                if !matches!(turn_kept, Agreement::Holds) {
                                    let mut named = BTreeMap::new();
                                    let mut more = vec![];
                                    let mut facts: Vec<_> = facts
                                        .iter()
                                        .map(|e| self.calls_named(e, &mut named, &mut more))
                                        .collect();
                                    let goal = self.calls_named(&self.inlined(&linear.1, 0), &mut named, &mut more);
                                    if !more.is_empty() {
                                        facts.extend(more);
                                        if crate::linear::holds(&facts, &goal) {
                                            turn_kept = Agreement::Holds;
                                        }
                                    }
                                }
                                kept(start_kept, turn_kept)
                            }
                            None => {
                                Err("its loop's values are named as the function's inputs"
                                    .to_string())
                            }
                        });
                let agreement = match self.by_induction(&at.then(&c.name), &f.takes, &with_body) {
                    true => Agreement::Holds,
                    false if matches!(kept, Some(Ok(()))) => Agreement::Holds,
                    false => match (self.claim(&f.takes, &with_body, &rows), kept) {
                        (Agreement::Unknown { why }, Some(Err(not))) => Agreement::Unknown {
                            why: format!("{why}; `by invariant`: {not}"),
                        },
                        (agreement, _) => linear(agreement, &with_body),
                    },
                };
                // Through what each opaque call it makes promises, as
                // linear facts (as a turn does, finding 46 E17).
                let agreement = match agreement {
                    Agreement::Unknown { .. } if self.promised_calls(&with_body) => Agreement::Holds,
                    agreement => agreement,
                };
                // A partial body: on symbolic runs, each `_` unknown (the
                // user's topic 2, C).
                let agreement = match agreement {
                    Agreement::Unknown { why } if crate::holes::calls_hole(&self.inlined(&with_body, 0)) => {
                        match crate::holes::read_claim(&self.library, &f.takes, &with_body, &Default::default()) {
                            crate::holes::Read::Holds => Agreement::Holds,
                            crate::holes::Read::Rests(on) => Agreement::Unknown {
                                why: format!("it rests on what the body's `_` gives: false where {on}"),
                            },
                            crate::holes::Read::Unknown => Agreement::Unknown { why },
                        }
                    }
                    agreement => agreement,
                };
                push(format!("claim `{}`", c.name), agreement);
            }
            // The claims of the record it gives, of the value it gives
            // (finding 10b): what the model makes keeps them.
            if let Type::Record(r) = &f.gives.1 {
                // No claim of a record is by induction or invariant
                // (M031, M033).
                let claims = self.records.get(r.name.as_str()).map(|r| &r.claims);
                for c in claims.into_iter().flatten() {
                    // Its ranges and promises read outside: `self` in
                    // them is what it takes, here what it gives.
                    let with_body = read_in(let_in("self", body, &c.holds));
                    let agreement = self.claim(&f.takes, &with_body, &rows);
                    let agreement = linear(agreement, &with_body);
                    push(
                        format!("claim `{}::{}` of what it gives", r.name, c.name),
                        agreement,
                    );
                }
            }
            // Each record the body makes on its way, as an argument or
            // in a `let` (finding 10b): what takes it counts on its
            // claims, so they are read where it is made.
            let gives = match &f.gives.1 {
                Type::Record(r) => Some(r.name.as_str()),
                _ => None,
            };
            let mut made = Vec::new();
            constructions(body, gives, true, &[], &[], &BTreeSet::new(), &mut made);
            for m in made {
                let Some(record) = self.records.get(m.record.name.as_str()) else {
                    continue;
                };
                for c in &record.claims {
                    let against = format!(
                        "claim `{}::{}` of the `{}` it makes",
                        m.record.name, c.name, m.record.name
                    );
                    if let Some(name) = &m.bound {
                        let why = format!("it is made of `{name}`, bound by a `match` or a loop, which agree does not read here");
                        push(against, Agreement::Unknown { why });
                        continue;
                    }
                    let holds = let_in("self", &m.make, &c.holds);
                    let holds_alone = holds.clone();
                    let guarded = match conjunction(m.guards.iter().cloned()) {
                        Some(g) => Expression::Apply(
                            Op::Or,
                            vec![
                                plain(Expression::Apply(Op::Not, vec![plain(g)])),
                                plain(holds),
                            ],
                        ),
                        None => holds,
                    };
                    let within = m
                        .lets
                        .iter()
                        .rev()
                        .fold(guarded, |e, (n, v)| let_in(n, v, &e));
                    let with_body = read_in(within);
                    // As linear facts: the promises and its `if`s known,
                    // the claim to show, each under its `let`s.
                    let wrap = |e: Expression<Op>| {
                        m.lets.iter().rev().fold(e, |e, (n, v)| let_in(n, v, &e))
                    };
                    let mut facts = promised.clone();
                    facts.extend(m.guards.iter().cloned().map(wrap));
                    let goal = wrap(holds_alone.clone());
                    // Its `if`s relate names: as linear facts too.
                    let agreement = match self.claim(&f.takes, &with_body, &rows) {
                        Agreement::Unknown { .. } if crate::linear::holds(&facts, &goal) => {
                            Agreement::Holds
                        }
                        agreement => agreement,
                    };
                    push(against, agreement);
                }
            }
            // The range of what it gives, as a claim the body keeps.
            if let Some((q, range)) = &f.ranges.gives {
                let with_body = let_in(&f.gives.0, body, &read_in(in_range(q, range)));
                let agreement = self.claim(&f.takes, &with_body, &rows);
                push(format!("its range `{q}: {range}`"), agreement);
            }
            // Each row: the body at its point, one run (finding 39 B).
            for (i, (e, row)) in f.facts.iter().zip(&rows).enumerate() {
                let exact = Exact {
                    log: crate::simulation::Log::kept(),
                    ..self.in_world(&e.given)
                };
                let ran = eval(&exact, &row.iter().cloned().collect(), body);
                // A test whose world is live: the model has no value for
                // that environment, and the row is judged on the system.
                if let Err(Fault::Op(Undefined::Unknown(g))) = &ran {
                    if self.world_of(at, g) == Some(&crate::model::World::Live) {
                        continue;
                    }
                }
                // The run stopped at a function with no body: what its
                // claims allow it to give decides the row (the user's B,
                // 2026-12-23).
                let one_run = e.takes.iter().all(crate::simulation::known);
                let stopped = match (&ran, &e.gives) {
                    (Err(Fault::Op(Undefined::Unknown(g))), Some(expected))
                        if one_run && self.functions.contains_key(g.as_str()) && !crate::holes::is_hole(g) =>
                    {
                        Some(self.allowed(&self.in_world(&e.given).calls, body, row, expected))
                    }
                    _ => None,
                };
                // Not where a stand-in plays the world: it answers what the
                // givens say, so the test must give it.
                let halted = e.origin.is_some()
                    && matches!(&ran, Err(Fault::Op(Undefined::Unknown(g))) if self.functions.contains_key(g.as_str())
                        && !matches!(self.world_of(at, g), Some(crate::model::World::Stub | crate::model::World::Replay(_))));
                // A test it stopped may make the call, or keep the route,
                // past there: the system says.
                let past = |agreement: Agreement| match agreement {
                    Agreement::Holds => Agreement::Holds,
                    _ if halted => Agreement::Open {
                        why: format!("the run stops before it, at {}", last_call(&exact.log)),
                    },
                    agreement => agreement,
                };
                for (call, agreement) in calls_made(&exact.log, &e.effects) {
                    push(format!("{}: the call `{call}`", e.named(i)), past(agreement));
                }
                for (route, agreement) in routes_kept(&exact, &e.effects) {
                    push(format!("{}: the route `{route}`", e.named(i)), past(agreement));
                }
                let mut made = exact.log.calls();
                for call in stopped.iter().flat_map(|s| s.made.clone()) {
                    if !made.contains(&call) {
                        made.push(call);
                    }
                }
                for (_, agreement) in self.givens_used(at, &made, &e.given) {
                    push(e.named(i), agreement);
                }
                for agreement in self.givens_kept(&e.given) {
                    push(e.named(i), agreement);
                }
                let Some(expected) = &e.gives else {
                    continue;
                };
                let here = at.to_string();
                if let Some(allowed) = stopped {
                    let call = last_call(&exact.log);
                    let agreement = match allowed.gives {
                        Gives::Expected => {
                            *self.last_given.borrow_mut() = allowed.claims.into_iter().collect();
                            Some(Agreement::Holds)
                        }
                        Gives::Other => {
                            let (claims, keep) = match allowed.claims.len() {
                                1 => ("claim", "keeps"),
                                _ => ("claims", "keep"),
                            };
                            Some(Agreement::Wrong {
                                code: A017,
                                why: match allowed.claims.is_empty() {
                                    true => format!("fails: whatever {call} gives, the run never gives {}", print::value(expected)),
                                    false => format!(
                                        "fails: {call} has no value here, and the {claims} {} {keep} the run from giving {}",
                                        given_names(&allowed.claims),
                                        print::value(expected)
                                    ),
                                },
                            })
                        }
                        // A fact says what is so: one the claims do not
                        // force lacks what its run needs (A014).
                        Gives::Either if !halted => None,
                        Gives::Either => Some(Agreement::Open {
                            why: match allowed.claims.is_empty() {
                                true => format!("nothing in the model says what {call} gives"),
                                false => format!("the claims {} do not settle what {call} gives", given_names(&allowed.claims)),
                            },
                        }),
                    };
                    if let Some(agreement) = agreement {
                        push(e.named(i), agreement);
                        continue;
                    }
                }
                // A partial body: the row holds when some values of its
                // `_` give it (the user's topic 2, D).
                if matches!(&ran, Err(Fault::Op(Undefined::Unknown(g))) if crate::holes::is_hole(g)) && one_run {
                    let calls = self.in_world(&e.given).calls;
                    let args: Vec<Value> = row.iter().map(|(_, v)| v.clone()).collect();
                    let agreement = match crate::holes::fit(&calls, &here, &args, expected, &Default::default()) {
                        crate::holes::Fit::Fits => Agreement::Holds,
                        crate::holes::Fit::Never(gave) => Agreement::Wrong {
                            code: A002,
                            why: format!(
                                "fails at {}: whatever its `_` give, the body gives {gave}, never {}",
                                point_of(row),
                                print::value(expected)
                            ),
                        },
                        crate::holes::Fit::Unknown(why) => Agreement::Unknown { why },
                    };
                    push(e.named(i), agreement);
                    continue;
                }
                let agreement = self.run_against(ran, expected, row, &exact.log, one_run, Some(&here));
                push(e.named(i), agreement);
            }
        }
        // Each row against each claim, the row's value read as what
        // the function gives.
        for (i, (e, row)) in f.facts.iter().zip(&rows).enumerate() {
            let Some(expected) = &e.gives else {
                continue;
            };
            for c in &f.claims {
                let mut values: BTreeMap<String, Value> = row.iter().cloned().collect();
                values.insert(f.gives.0.clone(), expected.clone());
                // A route claim: of the row's run, its calls kept.
                let routed = crate::symbolic::reads_trace(&c.holds);
                let outcome = match (&f.body, routed) {
                    (Some(body), true) => {
                        let exact = Exact {
                            log: crate::simulation::Log::kept(),
                            ..self.in_world(&e.given)
                        };
                        let traced = Expression::Apply(Op::Traced, vec![plain(body.clone())]);
                        self.eval_drawn(&exact, row.iter().cloned().collect(), &let_in(&f.gives.0, &traced, &c.holds))
                    }
                    _ => self.eval_drawn(&self.in_world(&e.given), values, &c.holds),
                };
                let agreement = match outcome {
                    Ok(Value::Truth(true)) => Agreement::Holds,
                    Err(Fault::Op(Undefined::Unknown(g))) => Agreement::Unknown {
                        why: no_value(&g, None),
                    },
                    Err(Fault::Op(e @ Undefined::EndlessRepeat { .. })) => endless(row, &e),
                    Err(Fault::Op(Undefined::Budget(why))) => Agreement::Unknown { why },
                    // False, or no value: a claim with none does not hold.
                    _ => Agreement::Fails {
                        at: row.clone(),
                        gives: Some(expected.clone()),
                        fault: None,
                    },
                };
                push(format!("{} against claim `{}`", e.named(i), c.name), agreement);
            }
        }
        // Two facts at one point that differ: check refuses them (M024).
        // Some value keeps all its claims.
        // Not of a stand-in's method: its claims are the contract's, read
        // where each part fulfils it.
        if f.claims.iter().any(|c| !crate::symbolic::reads_trace(&c.holds)) && !crate::generic::is_stub(&f.name)
            && !f.body.as_ref().is_some_and(calls_stub)
        {
            push("its claims together".to_string(), self.together(f, &rows));
        }
    }

    /// The claims of the record of type `t` that `e` reads, and of each
    /// record in its fields, a few levels down: what a function that
    /// takes it counts on (finding 10b).
    fn promises(&self, e: &Expression<Op>, t: &Type, depth: usize, out: &mut Vec<Expression<Op>>) {
        let Type::Record(r) = t else { return };
        if depth > 3 {
            return;
        }
        if let Some(record) = self.records.get(r.name.as_str()) {
            out.extend(record.claims.iter().map(|c| let_in("self", e, &c.holds)));
        }
        for (name, ft) in &r.fields {
            let field = Expression::Apply(Op::Field(name.clone()), vec![plain(e.clone())]);
            self.promises(&field, ft, depth + 1, out);
        }
    }

    /// `v`, written in a row as `what`, against the claims of each record
    /// in it, at any depth: one comparison each.
    fn row_value(&self, at: &Path, what: &str, v: &Value, agreed: &mut Vec<Agreed>) {
        for (claim, w, agreement) in record_claims(&self.records, &self.exact, v) {
            agreed.push(Agreed {
                at: at.clone(),
                against: format!(
                    "{what} = {} against record claim `{claim}`",
                    print::value(&w)
                ),
                agreement,
                given: vec![],
            });
        }
    }

    /// Whether `holds`, reading `over`, is true at every value of it: by
    /// bounds over all of them, then at points, `first` first.
    fn claim(
        &self,
        over: &[(String, Type)],
        holds: &Expression<Op>,
        first: &[Vec<(String, Value)>],
    ) -> Agreement {
        let bounded = self.bounded(over, holds);
        self.given();
        self.bounds_budget.borrow_mut().take();
        if bounded && self.surely_given(over, holds) == Some(true) {
            return Agreement::Holds;
        }
        self.given();
        let (mut tried, mut unknown) = (0, BTreeSet::new());
        let routed = crate::symbolic::reads_trace(holds);
        for point in self.candidates(over, holds, first) {
            tried += 1;
            // A route claim: each point a run of its own, its calls kept.
            let exact = match routed {
                true => Exact {
                    calls: self.exact.calls.clone(),
                    log: crate::simulation::Log::kept(),
                    run: Default::default(),
                },
                false => self.exact.clone(),
            };
            // `all x: T { p }` tried first at values drawn from this
            // point and the claim (the user's quantifier, D).
            let mut values: BTreeMap<String, Value> = point.iter().cloned().collect();
            let drawn = self.drawn(holds, &mut values);
            match eval(&exact, &values, &drawn) {
                Ok(Value::Truth(true)) => {}
                Err(Fault::Op(Undefined::Unknown(g))) => _ = unknown.insert(g),
                Err(Fault::Op(e @ Undefined::EndlessRepeat { .. })) => return endless(&point, &e),
                Err(Fault::Op(Undefined::Budget(why))) => return Agreement::Unknown { why },
                Ok(v) => {
                    // Broken by a value drawn for an `all`: said with it.
                    if let Some(w) = self.witness(holds, &point.iter().cloned().collect()) {
                        let at = match point.is_empty() {
                            true => String::new(),
                            false => format!("at {}, ", point_of(&point)),
                        };
                        return Agreement::Wrong {
                            code: A001,
                            why: format!("false {at}where {w}"),
                        };
                    }
                    return Agreement::Fails {
                        at: point,
                        gives: Some(v),
                        fault: None,
                    }
                }
                // No value: a claim with none does not hold.
                Err(e) => {
                    return Agreement::Fails {
                        at: point,
                        gives: None,
                        fault: said(&e),
                    }
                }
            }
        }
        // Every value of a finite domain, each true: shown, one by one.
        if self.size(over) == Some(tried) && unknown.is_empty() {
            return Agreement::Holds;
        }
        let budget = self.bounds_budget.borrow_mut().take();
        let why = match (unknown.first(), budget) {
            (Some(g), _) => no_value(&g, Some(tried)),
            // Bounds do not read calls: a route claim is read on runs.
            (None, _) if routed => format!(
                "true at the {tried} points tried; bounds do not read the calls of a run: `mitra mc` reads every path"
            ),
            (None, Some(why)) if bounded => format!(
                "not decided by bounds, which stopped at {why}, nor at {tried} points"
            ),
            (None, None) if bounded => format!(
                "not decided by bounds over all of what it reads, nor at {tried} points"
            ),
            (None, _) => format!("it reads an opaque record, which bounds cannot tell apart, and whose values are tried known in part, its opaque fields not known: not decided at {tried} points"),
        };
        Agreement::Unknown { why }
    }

    /// `e` shown as linear facts, each opaque call it makes named apart
    /// with its claims (a contract's laws on a stand-in among them).
    fn promised_calls(&self, e: &Expression<Op>) -> bool {
        // Under an `all`, for any value of its names: they are names as
        // any other to linear facts (the user's quantifier, D).
        let e = &without_every(e);
        if crate::linear::holds(&[], &self.inlined(e, 0)) || sides_hold(&[], &self.inlined(e, 0)) {
            return true;
        }
        let mut named = BTreeMap::new();
        let mut more = vec![];
        let goal = self.calls_named(&self.inlined(e, 0), &mut named, &mut more);
        let shown = !more.is_empty() && crate::linear::holds(&more, &goal);
        if shown {
            // What it rests on, said (A010): the claims of the calls read.
            let mut rests = BTreeSet::new();
            self.promises_read(&self.inlined(e, 0), &mut rests, 0);
            *self.last_given.borrow_mut() = rests.into_iter().collect();
        }
        shown
    }

    /// The claims of each function with no body `e` calls, and of those
    /// their claims call, by path: `Disk::big::below`.
    fn promises_read(&self, e: &Expression<Op>, out: &mut BTreeSet<String>, depth: usize) {
        let Expression::Apply(op, args) = e else { return };
        if let Op::Call(f, _) = op {
            if let Some(g) = self.functions.get(f.as_str()).filter(|g| g.body.is_none()) {
                for c in &g.claims {
                    if out.insert(format!("{f}::{}", c.name)) && depth < 4 {
                        self.promises_read(&c.holds, out, depth + 1);
                    }
                }
            }
        }
        for a in args {
            self.promises_read(&a.body, out, depth);
        }
    }

    /// `e` at `values`, each `all` in it first tried at drawn values.
    fn eval_drawn(&self, exact: &Exact, mut values: BTreeMap<String, Value>, e: &Expression<Op>) -> crate::expression::Outcome<Value, Undefined> {
        let drawn = self.drawn(e, &mut values);
        eval(exact, &values, &drawn)
    }

    /// The values drawn for an `all` over `types` whose body is `body`, at
    /// `values`: tuples, the first values of each first.
    fn tuples(&self, types: &[Type], body: &Expression<Op>, values: &BTreeMap<String, Value>) -> Vec<Vec<Value>> {
        let constants = self.constants(body);
        let held: Vec<Value> = values.values().cloned().collect();
        let lists: Vec<Vec<Value>> = types
            .iter()
            .map(|t| {
                let mut list: Vec<Value> = vec![];
                for v in &held {
                    parts_of(v, t, &self.exact, &mut list);
                }
                for v in self.values_of(t, &constants) {
                    if !list.contains(&v) {
                        list.push(v);
                    }
                }
                if matches!(t, Type::Encoded(c) if **c == Type::Char) {
                    let mut fresh = "fresh".to_string();
                    while list.contains(&Value::Text(fresh.clone())) {
                        fresh.push('\'');
                    }
                    list.push(Value::Text(fresh));
                }
                list
            })
            .collect();
        // Their tuples, the first values of each first, up to the points
        // a comparison tries.
        let mut tuples: Vec<Vec<Value>> = vec![vec![]];
        for list in &lists {
            let mut next = vec![];
            for t in &tuples {
                for v in list {
                    if next.len() < self.settings.points {
                        let mut t = t.clone();
                        t.push(v.clone());
                        next.push(t);
                    }
                }
            }
            tuples = next;
        }
        tuples
    }

    /// The first values drawn for an `all` of `e`, outside any binding,
    /// at which its body is false at `values`: `n = 1`.
    fn witness(&self, e: &Expression<Op>, values: &BTreeMap<String, Value>) -> Option<String> {
        let Expression::Apply(op, args) = e else { return None };
        if let (Op::Every(types), [arg]) = (op, args.as_slice()) {
            for tuple in self.tuples(types, &arg.body, values) {
                let mut at = values.clone();
                at.extend(arg.binds.iter().cloned().zip(tuple.iter().cloned()));
                if self.eval_drawn(&self.exact, at, &arg.body) == Ok(Value::Truth(false)) {
                    let shown: Vec<String> = arg.binds.iter().zip(&tuple).map(|(n, v)| format!("{n} = {}", print::value(v))).collect();
                    return Some(shown.join(", "));
                }
            }
            return None;
        }
        args.iter().filter(|a| a.binds.is_empty()).find_map(|a| self.witness(&a.body, values))
    }

    /// `e` with each `all x: T { p }` read first at values drawn for
    /// `x`: those of its type that `values` hold, at any depth, then the
    /// values worth trying of it, and a text none of them is. Each drawn
    /// value is put in `values` under a name of its own. A drawn value
    /// that breaks `p` is false; when none does, the `all` itself is read,
    /// which says true only over a finite type (the user's quantifier, D).
    fn drawn(&self, e: &Expression<Op>, values: &mut BTreeMap<String, Value>) -> Expression<Op> {
        let Expression::Apply(op, args) = e else { return e.clone() };
        let args: Vec<Arg<Op>> = args
            .iter()
            .map(|a| Arg {
                binds: a.binds.clone(),
                body: self.drawn(&a.body, values),
            })
            .collect();
        let Op::Every(types) = op else {
            return Expression::Apply(op.clone(), args);
        };
        let [arg] = args.as_slice() else {
            return Expression::Apply(op.clone(), args);
        };
        let tuples = self.tuples(types, &arg.body, values);
        let mut tries = vec![];
        for tuple in tuples {
            let mut body = arg.body.clone();
            for (name, v) in arg.binds.iter().zip(tuple).rev() {
                let at = format!("#all{}", values.len());
                values.insert(at.clone(), v);
                body = Expression::Apply(Op::Let, vec![plain(Expression::Name(at)), Arg { binds: vec![name.clone()], body }]);
            }
            tries.push(body);
        }
        let whole = Expression::Apply(op.clone(), args);
        tries.into_iter().rev().fold(whole, |rest, t| Expression::Apply(Op::And, vec![plain(t), plain(rest)]))
    }

    /// A claim `by induction` true by bounds where each call of its
    /// function on a part of its input gives what the claim says there:
    /// the step, every variant at once, the leaves among them.
    fn by_induction(&self, claim: &Path, over: &[(String, Type)], e: &Expression<Op>) -> bool {
        let Some(calls) = self.induction.get(&claim.to_string()) else {
            return false;
        };
        let library = Ranges {
            calls: calls.clone(),
        };
        let before = self.ranges.replace(library);
        self.given();
        let sure = self.bounded(over, e) && self.surely_given(over, e) == Some(true);
        self.ranges.replace(before);
        sure
    }

    /// A turn of a loop `by invariant` true by bounds, through the
    /// library where what it carries is any value that keeps the claim
    /// (`model::invariants`). Points cannot tell: that value has none.
    fn by_carrier(&self, claim: &Path, over: &[(String, Type)], e: &Expression<Op>) -> Agreement {
        let Some(calls) = self.invariant.get(&claim.to_string()) else {
            return Agreement::Unknown {
                why: "its loop is not read".to_string(),
            };
        };
        let library = Ranges {
            calls: calls.clone(),
        };
        let before = self.ranges.replace(library);
        self.given();
        self.bounds_budget.borrow_mut().take();
        let sure = self.bounded(over, e) && self.surely_given(over, e) == Some(true);
        self.ranges.replace(before);
        self.given();
        match (sure, self.bounds_budget.borrow_mut().take()) {
            (true, _) => Agreement::Holds,
            (false, Some(why)) => Agreement::Unknown {
                why: format!("not decided by bounds, which stopped at {why}"),
            },
            (false, None) => Agreement::Unknown {
                why: "not decided by bounds over any value it carries that keeps the claim"
                    .to_string(),
            },
        }
    }

    /// Whether some value keeps all the claims of `f` together. False by
    /// bounds whatever the values, or at every point of a finite domain;
    /// true at a point where all hold: its facts first, then what its
    /// body gives, then candidates; else unknown. A value of an opaque
    /// record is there one known by its name.
    fn together(&self, f: &Function, rows: &[Vec<(String, Value)>]) -> Agreement {
        self.naming.set(true);
        let said = self.fit(f, rows);
        self.naming.set(false);
        said
    }

    fn fit(&self, f: &Function, rows: &[Vec<(String, Value)>]) -> Agreement {
        let over: Vec<(String, Type)> = f.takes.iter().chain([&f.gives]).cloned().collect();
        if f.claims.is_empty() {
            return Agreement::Holds;
        }
        self.bounds_budget.borrow_mut().take();
        // Its ranges first: a value that keeps the claims is in them.
        let ranges = f
            .ranges
            .takes
            .iter()
            .chain(f.ranges.gives.iter().map(|(q, r)| (q, r)));
        let Some(all) = conjunction(
            ranges
                .map(|(n, r)| in_range(n, r))
                // A route claim is of a run, not of a value: not here.
                .chain(f.claims.iter().filter(|c| !crate::symbolic::reads_trace(&c.holds)).map(|c| c.holds.clone())),
        ) else {
            return Agreement::Holds;
        };
        let bounded = self.bounded(&over, &all);
        self.given();
        if bounded && self.surely_given(&over, &all) == Some(false) {
            return Agreement::Fails {
                at: vec![],
                gives: None,
                fault: None,
            };
        }
        self.given();
        let gives = |point: &[(String, Value)], v: &Value| {
            let mut point = point.to_vec();
            point.push((f.gives.0.clone(), v.clone()));
            point
        };
        let mut first: Vec<Vec<(String, Value)>> = f
            .facts
            .iter()
            .zip(rows)
            .filter_map(|(e, row)| e.gives.as_ref().map(|v| gives(row, v)))
            .collect();
        let keeps = |point: &[(String, Value)]| {
            self.eval_drawn(&self.exact, point.iter().cloned().collect(), &all) == Ok(Value::Truth(true))
        };
        if first.iter().any(|point| keeps(point)) {
            return Agreement::Holds;
        }
        // What the body gives, point by point: the first that keeps them
        // all ends the search, before the body is read anywhere else.
        if let Some(body) = &f.body {
            for point in self.candidates(&f.takes, body, rows) {
                if let Ok(v) = eval(&self.exact, &point.iter().cloned().collect(), body) {
                    let point = gives(&point, &v);
                    if keeps(&point) {
                        return Agreement::Holds;
                    }
                    first.push(point);
                }
            }
        }
        let (mut tried, mut unknown) = (0, BTreeSet::new());
        for point in self.candidates(&over, &all, &first) {
            tried += 1;
            match self.eval_drawn(&self.exact, point.iter().cloned().collect(), &all) {
                Ok(Value::Truth(true)) => return Agreement::Holds,
                Err(Fault::Op(Undefined::Unknown(g))) => _ = unknown.insert(g),
                Err(Fault::Op(e @ Undefined::EndlessRepeat { .. })) => return endless(&point, &e),
                Err(Fault::Op(Undefined::Budget(why))) => return Agreement::Unknown { why },
                _ => {}
            }
        }
        // Every value of a finite domain, none keeping them all.
        if self.size(&over) == Some(tried) && unknown.is_empty() {
            return Agreement::Fails {
                at: vec![],
                gives: None,
                fault: None,
            };
        }
        let budget = self.bounds_budget.borrow_mut().take();
        let why = match (unknown.first(), budget) {
            (Some(g), _) => no_value(&g, Some(tried)),
            (None, Some(why)) if bounded => format!(
                "not false by bounds, which stopped at {why}, and none of {tried} points keeps them all"
            ),
            (None, None) if bounded => format!(
                "not false by bounds, and none of {tried} points keeps them all"
            ),
            (None, _) => format!("it reads an opaque record, which bounds cannot tell apart: none of {tried} points keeps them all"),
        };
        Agreement::Unknown { why }
    }

    /// What bounds over every value of `over` say of `e`, when sure: the
    /// same in every reading, its first numbers (up to `splits`) each cut
    /// at zero. In a reading where the comparisons `e` joins by `&&` keep
    /// no value of a name, `e` is false there.
    fn surely(&self, over: &[(String, Type)], e: &Expression<Op>) -> Option<bool> {
        let all: BTreeMap<String, Bounds> = over
            .iter()
            .map(|(n, t)| (n.clone(), Bounds::any(&self.veiled(t))))
            .collect();
        let numbers: Vec<(&String, Numbers)> = over
            .iter()
            .filter_map(|(n, t)| match t {
                Type::Int => Some((n, Numbers::Int)),
                Type::Real => Some((n, Numbers::Real)),
                _ => None,
            })
            .take(self.settings.splits)
            .collect();
        let zero = || Some(Rational::integer(0));
        let mut readings = vec![all];
        for (n, of) in numbers {
            readings = readings
                .into_iter()
                .flat_map(|r| {
                    [
                        Span::Number(of, None, zero()),
                        Span::Number(of, zero(), None),
                    ]
                    .map(|span| {
                        let mut r = r.clone();
                        r.insert(
                            n.clone(),
                            Bounds {
                                span,
                                may_fault: false,
                            },
                        );
                        r
                    })
                })
                .collect();
        }
        // A sequence, empty or not (finding 46 E6): what a body does at
        // `xs.len() == 0` is read apart from the rest.
        let left = self.settings.splits.saturating_sub(over.iter().filter(|(_, t)| matches!(t, Type::Int | Type::Real)).count());
        let seqs: Vec<(&String, &Type)> = over
            .iter()
            .filter_map(|(n, t)| match t {
                Type::Seq(each) => Some((n, &**each)),
                _ => None,
            })
            .take(left)
            .collect();
        for (n, each) in seqs {
            let each = self.veiled(each);
            readings = readings
                .into_iter()
                .flat_map(|r| {
                    [(Some(0), Some(0)), (Some(1), None)].map(|(low, high)| {
                        let mut r = r.clone();
                        let span = Span::Seq(
                            each.clone(),
                            Box::new(Span::Number(
                                Numbers::Int,
                                low.map(Rational::integer),
                                high.map(Rational::integer),
                            )),
                            Box::new(Bounds::any(&each).span),
                            vec![],
                        );
                        r.insert(
                            n.clone(),
                            Bounds {
                                span,
                                may_fault: false,
                            },
                        );
                        r
                    })
                })
                .collect();
        }
        // Each side of an `if` on a comparison of the names read (finding
        // 46 E18): `if c < 1 { 1 } else { c }` read where `c < 1`, and
        // apart where `1 <= c`, each side's names cut to it.
        let mut tests = vec![];
        if_tests(e, &mut tests);
        for t in tests.into_iter().take(self.settings.splits) {
            let Some(other) = negated(&t) else { continue };
            let ranges = self.ranges.borrow();
            readings = readings
                .into_iter()
                .flat_map(|r| {
                    let sides: Vec<_> = [&t, &other].into_iter().filter_map(|side| ranges.kept(over, &r, side)).collect();
                    sides
                })
                .collect();
        }
        let mut sure = None;
        for bounds in readings {
            let here = match self.ranges.borrow().kept(over, &bounds, e) {
                None => Some(false),
                Some(_) => self.by_bounds(&bounds, e).and_then(|b| b.surely()),
            };
            let here = match here {
                Some(true) => here,
                _ if self.implied(over, &bounds, e) => Some(true),
                _ => here,
            };
            match (here, sure) {
                (None, _) => return None,
                (Some(h), Some(s)) if h != s => return None,
                (h, _) => sure = h,
            }
        }
        sure
    }

    /// Whether `e`, read as `let`s around `!p || … || c || …`, is true
    /// everywhere in `bounds`: each `c` read where the premises `p` keep
    /// their names (`Ranges::kept`), and true wherever a premise is false.
    /// Only premises that read no name a `let` binds, and only when no
    /// `let` value nor premise may fault in `bounds`, for a fault there
    /// would be what `e` gives: nor any conclusion, which may be read
    /// before a premise.
    fn implied(
        &self,
        over: &[(String, Type)],
        bounds: &BTreeMap<String, Bounds>,
        e: &Expression<Op>,
    ) -> bool {
        let mut lets: Vec<(String, Expression<Op>)> = Vec::new();
        let mut body = e;
        while let Expression::Apply(Op::Let, args) = body {
            match args.as_slice() {
                [value, then] if value.binds.is_empty() && then.binds.len() == 1 => {
                    lets.push((then.binds[0].clone(), value.body.clone()));
                    body = &then.body;
                }
                _ => return false,
            }
        }
        let mut disjuncts = Vec::new();
        let mut todo = vec![body];
        while let Some(d) = todo.pop() {
            match d {
                Expression::Apply(Op::Or, args)
                    if args.iter().all(|a| a.binds.is_empty()) && args.len() == 2 =>
                {
                    todo.push(&args[1].body);
                    todo.push(&args[0].body);
                }
                _ => disjuncts.push(d),
            }
        }
        let bound: BTreeSet<&str> = lets.iter().map(|(n, _)| n.as_str()).collect();
        let (mut premises, mut conclusions) = (Vec::new(), Vec::new());
        // Whether every premise is read before any conclusion.
        let mut premises_first = true;
        for d in disjuncts {
            match d {
                Expression::Apply(Op::Not, args)
                    if args.len() == 1
                        && args[0].binds.is_empty()
                        && !reads_any(&args[0].body, &bound) =>
                {
                    premises_first &= conclusions.is_empty();
                    premises.push(args[0].body.clone())
                }
                _ => conclusions.push(d.clone()),
            }
        }
        let (Some(premise), Some(conclusion)) = (
            premises
                .iter()
                .cloned()
                .reduce(|a, b| Expression::Apply(Op::And, vec![plain(a), plain(b)])),
            conclusions
                .into_iter()
                .reduce(|a, b| Expression::Apply(Op::Or, vec![plain(a), plain(b)])),
        ) else {
            return false;
        };
        let around = |inner: Expression<Op>, upto: usize| {
            lets[..upto]
                .iter()
                .rev()
                .fold(inner, |body, (n, v)| let_in(n, v, &body))
        };
        // No fault in `bounds`: each premise, read wherever `e` is.
        let safe_in = |b: &BTreeMap<String, Bounds>, x: Expression<Op>| matches!(self.by_bounds(b, &x), Some(b) if !b.may_fault);
        if !premises.iter().all(|p| safe_in(bounds, p.clone())) {
            return false;
        }
        let Some(kept) = self.ranges.borrow().kept(over, bounds, &premise) else {
            // No value keeps the premises: a premise is false, and `e`
            // true, wherever the premises are all read first.
            return premises_first || {
                (0..lets.len()).all(|i| safe_in(bounds, around(lets[i].1.clone(), i)))
                    && safe_in(bounds, around(conclusion, lets.len()))
            };
        };
        // A let's value is read only through its name, in a conclusion.
        // Every premise read first: a conclusion only where they all
        // hold, so only there may it not fault. Else a conclusion may be
        // read before a false premise: nowhere in `bounds`.
        let reach = if premises_first { &kept } else { bounds };
        if !(0..lets.len()).all(|i| safe_in(reach, around(lets[i].1.clone(), i)))
            || !safe_in(reach, around(conclusion.clone(), lets.len()))
        {
            return false;
        }
        let read = around(conclusion, lets.len());
        self.by_bounds(&kept, &read).and_then(|b| b.surely()) == Some(true)
    }

    /// A029: each `x as T` that narrows, in a body, where bounds do not
    /// show `x` fits in `T` (the user's go on `as`, 2026-12-19). Bounds
    /// read the inputs' types, the `if` tests around the cast, and the
    /// claims of each input's record (`claim small: self.items.len() <=
    /// 10000`), `self` read as that input: a length or a number field
    /// of an input (`xs.len()`, `r.items.len()`, `r.count`) is read as a
    /// number of its own, a length at 0 or more. Not a refusal: a run
    /// past the range has no value, and mc, search and a test check it.
    fn casts_unshown(&self, model: &Model) -> Vec<Finding> {
        let mut out = Vec::new();
        for part in &model.parts {
            if part.file.as_deref().is_some_and(|f| f.starts_with("std/")) {
                continue;
            }
            for f in &part.functions {
                let Some(body) = &f.body else { continue };
                let inputs: BTreeSet<String> = f.takes.iter().map(|(n, _)| n.clone()).collect();
                let mut casts = Vec::new();
                casts_in(body, &[], &inputs, &mut casts);
                let at = Path::to(&[&part.name, &f.name]);
                let types: BTreeMap<String, Type> = f.takes.iter().cloned().collect();
                // The claims of each input's record, of that input.
                let mut records: Vec<Expression<Op>> = Vec::new();
                for (n, t) in &f.takes {
                    let Type::Record(r) = t else { continue };
                    for c in self.records.get(r.name.as_str()).map_or(&[][..], |r| &r.claims[..]) {
                        records.push(crate::expression::substitute(&c.holds, "self", &Expression::Name(n.clone())));
                    }
                }
                for (m, x, guards) in casts {
                    let mut atoms = Atoms::default();
                    let x_read = atoms.abstracted(&x, &types);
                    let premises: Vec<Expression<Op>> = guards
                        .iter()
                        .chain(&records)
                        .map(|g| atoms.abstracted(g, &types))
                        .collect();
                    let mut over = f.takes.clone();
                    over.extend(atoms.names.iter().map(|(_, n, t)| (n.clone(), t.clone())));
                    let known: BTreeSet<String> = over.iter().map(|(n, _)| n.clone()).collect();
                    if !crate::expression::free(&x_read).is_subset(&known) {
                        continue;
                    }
                    let number = |n: BigInt| Expression::Apply(Op::Int(n), vec![]);
                    let at_most = |a: Expression<Op>, b: Expression<Op>| Expression::Apply(Op::AtMost, vec![plain(a), plain(b)]);
                    let whole = Expression::Apply(Op::As(None), vec![plain(x_read)]);
                    let fits = Expression::Apply(
                        Op::And,
                        vec![plain(at_most(number(m.lowest()), whole.clone())), plain(at_most(whole, number(m.highest())))],
                    );
                    // Premises that read what `over` names only; a length
                    // at 0 or more.
                    let lengths = atoms.names.iter().filter(|(_, _, t)| *t == Type::Int).map(|(_, n, _)| at_most(number(BigInt::from(0)), Expression::Name(n.clone())));
                    let premises: Vec<Expression<Op>> = premises
                        .into_iter()
                        .filter(|g| crate::expression::free(g).is_subset(&known))
                        .chain(lengths)
                        .collect();
                    let claim = premises.iter().rev().fold(fits, |c, g| {
                        Expression::Apply(Op::Or, vec![plain(Expression::Apply(Op::Not, vec![plain(g.clone())])), plain(c)])
                    });
                    if self.surely(&over, &claim) == Some(true) {
                        continue;
                    }
                    let shown = crate::print::sim(&x);
                    let bound = match atoms.names.iter().find(|(_, _, t)| *t == Type::Int) {
                        Some((written, _, _)) => format!("Bound `{written}`: a claim on its record (`claim small: self.items.len() <= 10000`) or an `if` test around the cast"),
                        None => "Guard it with an `if`, give what it reads a narrower type, or write `try_from`".to_string(),
                    };
                    out.push(Finding {
                        code: A029,
                        at: at.clone(),
                        message: format!(
                            "`{shown} as {}` fits only while `{shown}` is from {} to {}, and bounds do not show it is: a run past that has no value. {bound}; else mc, search and a test of the code check it",
                            m.name(),
                            m.lowest(),
                            m.highest()
                        ),
                    });
                }
            }
        }
        out
    }

    /// `e` read by bounds, none on a fault; a budget reached is kept to
    /// be said (`bounds_budget`).
    fn by_bounds(&self, bounds: &BTreeMap<String, Bounds>, e: &Expression<Op>) -> Option<Bounds> {
        match eval(&*self.ranges.borrow(), bounds, e) {
            Ok(b) => Some(b),
            Err(Fault::Op(Undefined::Budget(why))) => {
                self.bounds_budget.borrow_mut().get_or_insert(why);
                None
            }
            Err(_) => None,
        }
    }

    /// Whether bounds may be read of `e` over `over`: no value of an
    /// opaque record is read, there or through the calls `e` makes.
    fn bounded(&self, _over: &[(String, Type)], e: &Expression<Op>) -> bool {
        let signature = |f: &Function| -> bool {
            f.takes
                .iter()
                .chain([&f.gives])
                .any(|(_, t)| self.opaque_in(t))
        };
        !self
                .called(e, true)
                .iter()
                .any(|f| self.functions.get(f).is_some_and(|f| signature(f)))
    }

    /// `t`, each opaque record in it read as the fields a record with
    /// `..` does not state: any value, never equal or different surely
    /// (finding 46 E6). What holds it, a variant or a sequence, is read
    /// as ever: `None == None` holds, whatever `T` is.
    fn veiled(&self, t: &Type) -> Type {
        match t {
            Type::Record(r) if r.name == crate::model::REST => t.clone(),
            Type::Record(r) if self.opaque.contains(r.name.as_str()) => crate::model::rest_type(),
            Type::Record(r) => Type::Record(crate::simulation::Record {
                name: r.name.clone(),
                args: r.args.iter().map(|t| self.veiled(t)).collect(),
                fields: r.fields.iter().map(|(n, t)| (n.clone(), self.veiled(t))).collect(),
            }),
            Type::Enum(e) => Type::Enum(crate::simulation::Enum {
                name: e.name.clone(),
                args: e.args.iter().map(|t| self.veiled(t)).collect(),
                variants: e
                    .variants
                    .iter()
                    .map(|(n, ts)| (n.clone(), ts.iter().map(|t| self.veiled(t)).collect()))
                    .collect(),
                fields: e.fields.clone(),
            }),
            Type::Seq(t) => Type::Seq(Box::new(self.veiled(t))),
            Type::Encoded(t) => Type::Encoded(Box::new(self.veiled(t))),
            _ => t.clone(),
        }
    }

    /// Whether a value of `t` holds a value of an opaque record.
    fn opaque_in(&self, t: &Type) -> bool {
        match t {
            Type::Fn(..) => false,
            // Bounds hold the fields a record with `..` does not state.
            Type::Record(r) if r.name == crate::model::REST => false,
            Type::Record(r) => {
                self.opaque.contains(r.name.as_str())
                    || r.fields.iter().any(|(_, t)| self.opaque_in(t))
            }
            Type::Enum(e) => e
                .variants
                .iter()
                .any(|(_, ts)| ts.iter().any(|t| self.opaque_in(t))),
            Type::Seq(t) | Type::Encoded(t) => self.opaque_in(t),
            // Bounds hold any letter or byte.
            Type::Truth | Type::Int | Type::Real | Type::Param { .. } => false,
            Type::Char | Type::Byte | Type::Machine(_) => false,
        }
    }

    /// The functions `e` calls, however far: through bodies, and through
    /// claims too when `claims` (bounds read the claims of a function
    /// with no body).
    fn called(&self, e: &Expression<Op>, claims: bool) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        let mut todo = vec![e];
        while let Some(e) = todo.pop() {
            let Expression::Apply(op, args) = e else {
                continue;
            };
            if let Op::Call(f, _) = op {
                if found.insert(f.clone()) {
                    if let Some(function) = self.functions.get(f) {
                        todo.extend(function.body.iter());
                        if claims {
                            todo.extend(function.claims.iter().map(|c| &c.holds));
                        }
                    }
                }
            }
            todo.extend(args.iter().map(|a| &a.body));
        }
        found
    }

    /// The numbers and texts `e` writes, and those of the functions it
    /// calls, however far.
    fn constants(&self, e: &Expression<Op>) -> Constants {
        let mut todo = vec![e];
        for f in self.called(e, true) {
            if let Some(function) = self.functions.get(&f) {
                todo.extend(function.body.iter());
                todo.extend(function.claims.iter().map(|c| &c.holds));
            }
        }
        let (mut found, mut texts, mut chars) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        while let Some(e) = todo.pop() {
            if let Expression::Apply(op, args) = e {
                match op {
                    Op::Int(n) => _ = found.insert(Rational::integer(n.clone())),
                    Op::Real(q) => _ = found.insert(q.clone()),
                    Op::Text(s) => _ = texts.insert(s.clone()),
                    Op::Char(c) => _ = chars.insert(c.clone()),
                    _ => {}
                }
                todo.extend(args.iter().map(|a| &a.body));
            }
        }
        Constants {
            numbers: found.into_iter().collect(),
            texts: texts.into_iter().collect(),
            chars: chars.into_iter().collect(),
        }
    }

    /// How many values `over` has together, when few enough to list.
    fn size(&self, over: &[(String, Type)]) -> Option<usize> {
        let domains = self.domains.borrow();
        over.iter()
            .map(|(n, t)| match domains.get(n) {
                Some(range) => size_of_range(range),
                None => self.size_of(t),
            })
            .try_fold(1usize, |n, k| n.checked_mul(k?))
    }

    /// How many values `t` has, when few enough to list: an opaque
    /// record's are unknown.
    fn size_of(&self, t: &Type) -> Option<usize> {
        match t {
            Type::Fn(..) => None,
            Type::Truth => Some(2),
            Type::Record(r) if self.opaque.contains(r.name.as_str()) => None,
            Type::Record(r) => r
                .fields
                .iter()
                .map(|(_, t)| self.size_of(t))
                .try_fold(1usize, |n, k| n.checked_mul(k?)),
            // A tree: as many values as it is tall, too many to list.
            Type::Enum(e) if e.cut() => None,
            Type::Enum(e) => e
                .variants
                .iter()
                .map(|(_, ts)| {
                    ts.iter()
                        .map(|t| self.size_of(t))
                        .try_fold(1usize, |n, k| n.checked_mul(k?))
                })
                .try_fold(0usize, |n, k| n.checked_add(k?)),
            // Sequences of every length: too many to list.
            Type::Int | Type::Real | Type::Seq(_) | Type::Param { .. } => None,
            Type::Encoded(_) | Type::Char | Type::Byte => None,
            // A machine integer of 16 bits or fewer: every value listed.
            Type::Machine(m) => m.size(),
        }
    }

    /// Up to `Settings::points` points of `over`, each once: `first`,
    /// then each name's values combined, the smallest combinations first.
    /// With nothing to read, the one point `()`.
    fn candidates(
        &self,
        over: &[(String, Type)],
        e: &Expression<Op>,
        first: &[Vec<(String, Value)>],
    ) -> Vec<Vec<(String, Value)>> {
        let n = self.settings.points;
        let mut points: Vec<Vec<(String, Value)>> = Vec::new();
        let mut seen: BTreeSet<Vec<Value>> = BTreeSet::new();
        for point in first {
            let values = point.iter().map(|(_, v)| v.clone()).collect();
            if points.len() < n && seen.insert(values) {
                points.push(point.clone());
            }
        }
        // Then the facts made one step smaller, one input at a time:
        // a part of a tree in its place, one value fewer in a sequence.
        // Each keeps the names the row joins, where values drawn
        // apart rarely meet (a binding around the very name substituted,
        // finding 53). At most half the points, the rest drawn below.
        let near = points.len() + n / 2;
        for point in first {
            for (k, (_, v)) in point.iter().enumerate() {
                for smaller in shrinks(v) {
                    let mut p = point.clone();
                    p[k].1 = smaller;
                    let values = p.iter().map(|(_, v)| v.clone()).collect();
                    if points.len() < near.min(n) && seen.insert(values) {
                        points.push(p);
                    }
                }
            }
        }
        let constants = self.constants(e);
        let domains = self.domains.borrow();
        // In a range, every number when they all fit in `n` together,
        // else the values worth trying that lie in it, and its ends.
        let every = self.size(over).is_some_and(|k| k <= n);
        let lists: Vec<Vec<Value>> = over
            .iter()
            .map(|(name, t)| match domains.get(name) {
                Some(range) if every => num_iter(range).map(Value::Int).collect(),
                Some(range) => {
                    let ends = [&range.low, &range.high].map(|e| Value::Int(e.clone()));
                    let mut values: Vec<Value> = self
                        .values_of(t, &constants)
                        .into_iter()
                        .filter(|v| range.holds(v))
                        .collect();
                    for v in ends {
                        if !values.contains(&v) {
                            values.push(v);
                        }
                    }
                    values
                }
                None => self.values_of(t, &constants),
            })
            .collect();
        if lists.iter().any(Vec::is_empty) {
            return points;
        }
        // Index tuples by their sum, smallest first, until `n`.
        let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
        let mut sum = 0;
        while points.len() < n && (sum == 0 || sum < longest * over.len()) {
            let mut tuples = vec![vec![]];
            for list in &lists {
                tuples = tuples
                    .into_iter()
                    .flat_map(|t: Vec<usize>| {
                        (0..list.len()).map(move |i| [t.clone(), vec![i]].concat())
                    })
                    .filter(|t| t.iter().sum::<usize>() <= sum)
                    .collect();
            }
            for t in tuples
                .into_iter()
                .filter(|t| t.iter().sum::<usize>() == sum)
            {
                let values: Vec<Value> = t.iter().zip(&lists).map(|(&i, l)| l[i].clone()).collect();
                if points.len() < n && seen.insert(values.clone()) {
                    points.push(
                        over.iter()
                            .map(|(name, _)| name.clone())
                            .zip(values)
                            .collect(),
                    );
                }
            }
            sum += 1;
        }
        points
    }

    /// Values of `t` worth trying: small ones, the constants, and their
    /// neighbours, in that order, each once. Of a record, every value
    /// when they are at most `Settings::points`, else the i-th value of
    /// each field together; of an opaque record, none, or two known by
    /// their names (`naming`).
    fn values_of(&self, t: &Type, constants: &Constants) -> Vec<Value> {
        self.values_in(t, constants, &[], self.settings.height)
    }

    /// `values_of`, inside the enums `around`; a tree no taller than
    /// `height` levels more (`Settings::height`).
    fn values_in(
        &self,
        t: &Type,
        constants: &Constants,
        around: &[&crate::simulation::Enum],
        height: usize,
    ) -> Vec<Value> {
        let small = [0i64, 1, -1, 2, -2];
        let mut out: Vec<Value> = Vec::new();
        // No more than one comparison tries: a tree of sequences of trees
        // has too many values to write each (46 E9).
        let most = self.settings.points;
        let mut add = |v: Value| {
            if out.len() < most && !out.contains(&v) {
                out.push(v);
            }
        };
        match t {
            Type::Fn(..) => {}
            Type::Truth => {
                add(Value::Truth(false));
                add(Value::Truth(true));
            }
            Type::Int => {
                for n in small {
                    add(Value::Int(n.into()));
                }
                for c in constants.numbers.iter().filter(|c| c.is_integer()) {
                    let n = c.numer().clone();
                    for d in [0i64, -1, 1] {
                        add(Value::Int(&n + d));
                    }
                }
            }
            // Its every value when few, else small ones, its ends and the
            // constants (dry run, choice A1).
            Type::Machine(m) => {
                if let Some(size) = m.size().filter(|n| *n <= self.settings.points) {
                    let mut n = m.lowest();
                    for _ in 0..size {
                        add(Value::Fixed(*m, n.clone()));
                        n += 1;
                    }
                } else {
                    let mut near: Vec<BigInt> = small.iter().map(|n| BigInt::from(*n)).collect();
                    near.extend([m.lowest(), m.lowest() + 1, m.highest() - 1, m.highest()]);
                    for c in constants.numbers.iter().filter(|c| c.is_integer()) {
                        for d in [0i64, -1, 1] {
                            near.push(c.numer() + d);
                        }
                    }
                    for n in near.into_iter().filter(|n| m.holds(n)) {
                        add(Value::Fixed(*m, n));
                    }
                }
            }
            Type::Real => {
                for n in small {
                    add(Value::Real(Rational::integer(n)));
                }
                add(Value::Real(Rational::new(1, 2).expect("2 is not 0")));
                for c in &constants.numbers {
                    for d in [0i64, -1, 1] {
                        add(Value::Real(c.plus(&Rational::integer(d))));
                    }
                }
            }
            Type::Record(r) if self.opaque.contains(r.name.as_str()) => {
                if self.naming.get() {
                    for name in ["a", "b"] {
                        add(Value::Named(t.clone(), name.to_string()));
                    }
                }
            }
            Type::Record(r) => {
                // A field of which no value is written (an opaque record)
                // is not known: the record is known in part (finding 2).
                let fields: Vec<Vec<Option<Value>>> = r
                    .fields
                    .iter()
                    .map(|(_, t)| {
                        let values = self.values_in(t, constants, around, height);
                        match values.is_empty() {
                            true => vec![None],
                            false => values.into_iter().map(Some).collect(),
                        }
                    })
                    .collect();
                // A field that is a tree past the tallest tried: no value
                // of the record either, so a sequence of it is only `[]`
                // there (a rose tree's arguments).
                let past = r.fields.iter().zip(&fields).any(|((_, t), f)| {
                    matches!(t, Type::Enum(e) if e.cut()) && f.iter().all(Option::is_none)
                });
                if past {
                    return out;
                }
                if self.size_of(t).is_some_and(|k| k <= self.settings.points) {
                    for values in product(&fields) {
                        add(Value::partial(r.clone(), values));
                    }
                } else {
                    let most = fields.iter().map(Vec::len).max().unwrap_or(1).max(1);
                    for i in 0..most {
                        let values = fields
                            .iter()
                            .map(|f| f[i.min(f.len() - 1)].clone())
                            .collect();
                        add(Value::partial(r.clone(), values));
                    }
                }
            }
            // Each variant: what it holds, every value together when few
            // enough, else the i-th of each; none when what it holds has
            // no value written (an opaque record).
            // Where a tree holds itself: the tree around it, one level
            // lower; none past the tallest.
            Type::Enum(e) if e.cut() => {
                let full = around.iter().rev().find(|a| a.name == e.name);
                if let (Some(full), Some(lower)) = (full, height.checked_sub(1)) {
                    let full = Type::Enum((*full).clone());
                    for v in self.values_in(&full, constants, around, lower) {
                        add(v);
                    }
                }
            }
            Type::Enum(e) => {
                let around: Vec<&crate::simulation::Enum> =
                    around.iter().copied().chain([e]).collect();
                let around = around.as_slice();
                let few = self.size_of(t).is_some_and(|k| k <= self.settings.points);
                for (i, (_, ts)) in e.variants.iter().enumerate() {
                    let holds: Vec<Vec<Option<Value>>> = ts
                        .iter()
                        .map(|t| {
                            self.values_in(t, constants, around, height)
                                .into_iter()
                                .map(Some)
                                .collect()
                        })
                        .collect();
                    if holds.iter().any(Vec::is_empty) {
                        continue;
                    }
                    let rows: Vec<Vec<Option<Value>>> = match few {
                        true => product(&holds),
                        false => {
                            let most = holds.iter().map(Vec::len).max().unwrap_or(1).max(1);
                            (0..most)
                                .map(|k| {
                                    holds
                                        .iter()
                                        .map(|h| h[k.min(h.len() - 1)].clone())
                                        .collect()
                                })
                                .collect()
                        }
                    };
                    for row in rows {
                        add(Value::Variant(
                            e.clone(),
                            i,
                            row.into_iter().flatten().collect(),
                        ));
                    }
                }
            }
            // Up to `Settings::length` values: the empty one first, then
            // for each length, from each value of its type on, the next
            // ones in turn, and that value repeated.
            Type::Seq(t) => {
                let each = self.values_in(t, constants, around, height);
                add(Value::Seq((**t).clone(), vec![]));
                for k in 1..=self.settings.length {
                    for i in 0..each.len() {
                        let turn = (0..k).map(|j| each[(i + j) % each.len()].clone());
                        add(Value::Seq((**t).clone(), turn.collect()));
                        add(Value::Seq((**t).clone(), vec![each[i].clone(); k]));
                    }
                }
            }
            // Text: the empty one, the texts the model writes, each two
            // of them joined, and their prefixes (finding 3, step 3).
            Type::Encoded(_) => {
                add(Value::Text(String::new()));
                for s in &constants.texts {
                    add(Value::Text(s.clone()));
                }
                for a in &constants.texts {
                    for b in &constants.texts {
                        add(Value::Text(format!("{a}{b}")));
                    }
                }
                for s in &constants.texts {
                    for (k, _) in s.char_indices().skip(1) {
                        add(Value::Text(s[..k].to_string()));
                    }
                }
            }
            // A char: `'a'`, the chars the model writes, and each
            // grapheme of the texts it writes.
            Type::Char => {
                use unicode_segmentation::UnicodeSegmentation;
                add(Value::Char("a".to_string()));
                for c in &constants.chars {
                    add(Value::Char(c.clone()));
                }
                for s in &constants.texts {
                    for g in s.graphemes(true) {
                        add(Value::Char(g.to_string()));
                    }
                }
            }
            // No value of a byte is written yet.
            Type::Byte | Type::Param { .. } => {}
        }
        out
    }

    /// What one run of a row says, against the value it expects
    /// (finding 39 B): holds or fails, never unknown, unless it is not
    /// one run (an input known only in part).
    fn run_against(
        &self,
        ran: Result<Value, Fault<Undefined>>,
        expected: &Value,
        row: &[(String, Value)],
        log: &crate::simulation::Log,
        one_run: bool,
        here: Option<&str>,
    ) -> Agreement {
        match ran {
            Ok(v) => match matches(&v, expected) {
                Ok(true) => Agreement::Holds,
                Ok(false) => Agreement::Fails {
                    at: row.to_vec(),
                    gives: Some(v),
                    fault: None,
                },
                Err(g) => Agreement::Unknown {
                    why: format!("`{g}` is not known, and only it could tell"),
                },
            },
            // A partial body: whether some values of its `_` give it
            // (the user's topic 2, D), in the model's own world.
            Err(Fault::Op(Undefined::Unknown(g))) if one_run && crate::holes::is_hole(&g) && here.is_some() => {
                let args: Vec<Value> = row.iter().map(|(_, v)| v.clone()).collect();
                match crate::holes::fit(&self.library, here.unwrap_or_default(), &args, expected, &Default::default()) {
                    crate::holes::Fit::Fits => Agreement::Holds,
                    crate::holes::Fit::Never(gave) => Agreement::Wrong {
                        code: A002,
                        why: format!(
                            "fails at {}: whatever its `_` give, the body gives {gave}, never {}",
                            point_of(row),
                            print::value(expected)
                        ),
                    },
                    crate::holes::Fit::Unknown(why) => Agreement::Unknown { why },
                }
            }
            Err(Fault::Op(Undefined::Unknown(g))) if one_run && self.functions.contains_key(g.as_str()) => {
                let call = log
                    .calls()
                    .into_iter()
                    .rev()
                    .find(|(h, _)| *h == g)
                    .map_or(format!("{g}(…)"), |(h, at)| format!("{h}{}", print::values(&at)));
                Agreement::Wrong {
                    code: A014,
                    why: format!(
                        "fails: no value for `{call}`: the run calls it, and nothing gives it there; give it in the row (`given {call} -> …`), or give `{g}` a body"
                    ),
                }
            }
            Err(Fault::Op(Undefined::Unknown(g))) => Agreement::Unknown {
                why: no_value(&g, None),
            },
            // Two givens with `_` for one call (red team, 2026-11-28; a
            // code of its own, N4, 2026-11-30).
            Err(Fault::Op(Undefined::Ambiguous(why))) => Agreement::Wrong {
                code: A026,
                why: format!("fails: {why}; give the call at its own arguments to say which"),
            },
            Err(Fault::Op(e @ Undefined::EndlessRepeat { .. })) if one_run => Agreement::Wrong {
                code: A013,
                why: format!("fails, at {}, {}", point_of(row), e.endless(here).unwrap_or_default()),
            },
            Err(Fault::Op(e @ Undefined::EndlessRepeat { .. })) => endless(row, &e),
            Err(Fault::Op(Undefined::Budget(why))) if one_run => Agreement::Wrong {
                code: A016,
                why: format!("fails, at {}, {why} before the run gave a value", point_of(row)),
            },
            Err(Fault::Op(Undefined::Budget(why))) => Agreement::Unknown { why },
            Err(e) => Agreement::Fails {
                at: row.to_vec(),
                gives: None,
                fault: said(&e),
            },
        }
    }

    /// `e` with each call of a function with a body written as that body
    /// at its arguments, a few calls deep (finding 39 H): what linear
    /// facts read of a loop's block, seen through the functions it calls.
    /// A body is what its call means, so this is sound however deep; four
    /// calls deep, it stops, a call left as it is.
    /// `e` with each call of a function with no body and claims named
    /// apart (`__call0`, the same call the same name), and in `facts` its
    /// claims of that name: what linear facts can read of a call
    /// (finding 46 E17).
    fn calls_named(
        &self,
        e: &Expression<Op>,
        named: &mut BTreeMap<String, String>,
        facts: &mut Vec<Expression<Op>>,
    ) -> Expression<Op> {
        let mut said = Vec::new();
        let e = self.calls_said(e, named, &mut said);
        facts.extend(said.into_iter().map(|(_, holds)| holds));
        e
    }

    /// `calls_named`, each fact with the path of the claim it is.
    fn calls_said(
        &self,
        e: &Expression<Op>,
        named: &mut BTreeMap<String, String>,
        facts: &mut Vec<(String, Expression<Op>)>,
    ) -> Expression<Op> {
        let mut calls = Vec::new();
        let e = self.apart(e, named, &mut calls);
        // The calls a claim reads are named too: a law over two functions
        // relates their two calls. Four calls deep: one over a function at
        // another input, `r <= f(n + 1)`, never ends.
        for _ in 0..4 {
            for (call, n) in std::mem::take(&mut calls) {
                let Expression::Apply(Op::Call(f, _), args) = &call else { continue };
                let Some(g) = self.functions.get(f.as_str()) else { continue };
                if let Some((q, range)) = &g.ranges.gives {
                    facts.push((format!("{f} -> {q}: {range}"), in_range(&n, range)));
                }
                for c in &g.claims {
                    // Each input apart first, then its argument, then the result.
                    let mut holds = c.holds.clone();
                    for (i, (p, _)) in g.takes.iter().enumerate() {
                        holds = crate::expression::substitute(&holds, p, &Expression::Name(format!("{p}#call#{i}")));
                    }
                    holds = crate::expression::substitute(&holds, &g.gives.0, &Expression::Name(n.clone()));
                    for (i, ((p, _), a)) in g.takes.iter().zip(args).enumerate() {
                        holds = crate::expression::substitute(&holds, &format!("{p}#call#{i}"), &a.body);
                    }
                    facts.push((format!("{f}::{}", c.name), self.apart(&holds, named, &mut calls)));
                }
            }
        }
        e
    }

    /// `e` with what has a value whatever its names worked out, under its
    /// `&&` and `||`: `c <= 50 || 0 > 3` is `c <= 50`.
    fn worked(&self, e: &Expression<Op>) -> Expression<Op> {
        if let Ok(Value::Truth(b)) = eval(&self.exact, &BTreeMap::new(), e) {
            return Expression::Apply(Op::Truth(b), vec![]);
        }
        let Expression::Apply(op @ (Op::And | Op::Or), args) = e else { return e.clone() };
        // `true && b` and `false || b` are `b`; the other of each is itself.
        let idle = Expression::Apply(Op::Truth(*op == Op::And), vec![]);
        let ends = Expression::Apply(Op::Truth(*op == Op::Or), vec![]);
        let sides: Vec<Expression<Op>> = args.iter().map(|a| self.worked(&a.body)).filter(|a| *a != idle).collect();
        match sides.as_slice() {
            // A side read only where the other lets it: the first decides.
            [first, ..] if *first == ends => ends,
            [one] => one.clone(),
            _ => Expression::Apply(op.clone(), sides.into_iter().map(plain).collect()),
        }
    }

    /// `e` with each call of a function with no body and claims named
    /// apart, the calls not named before added to `calls`.
    fn apart(
        &self,
        e: &Expression<Op>,
        named: &mut BTreeMap<String, String>,
        calls: &mut Vec<(Expression<Op>, String)>,
    ) -> Expression<Op> {
        let Expression::Apply(op, args) = e else {
            return e.clone();
        };
        let args: Vec<Arg<Op>> = args
            .iter()
            .map(|a| Arg {
                binds: a.binds.clone(),
                body: self.apart(&a.body, named, calls),
            })
            .collect();
        let claimed = match op {
            Op::Call(f, _) if args.iter().all(|a| a.binds.is_empty()) => self
                .functions
                .get(f.as_str())
                .is_some_and(|g| g.body.is_none() && !g.claims.is_empty() && g.takes.len() == args.len()),
            _ => false,
        };
        let call = Expression::Apply(op.clone(), args);
        if !claimed {
            return call;
        }
        // By what it reads, not where it is written.
        let key = crate::print::sim(&call);
        if let Some(n) = named.get(&key) {
            return Expression::Name(n.clone());
        }
        let n = format!("__call{}", named.len());
        named.insert(key, n.clone());
        calls.push((call, n.clone()));
        Expression::Name(n)
    }

    fn inlined(&self, e: &Expression<Op>, depth: usize) -> Expression<Op> {
        self.inlined_in(e, depth, &[])
    }

    /// `inlined`, the functions in `on` being inlined around `e`: a call
    /// of one of them is kept, as a recursive function's body only
    /// writes the call again, each time larger.
    fn inlined_in(&self, e: &Expression<Op>, depth: usize, on: &[&str]) -> Expression<Op> {
        let Expression::Apply(op, args) = e else {
            return e.clone();
        };
        let args: Vec<Arg<Op>> = args
            .iter()
            .map(|a| Arg {
                binds: a.binds.clone(),
                body: self.inlined_in(&a.body, depth, on),
            })
            .collect();
        let callee = match op {
            Op::Call(f, _) if depth < 4 && !on.contains(&f.as_str()) && args.iter().all(|a| a.binds.is_empty()) => {
                self.functions.get(f.as_str()).and_then(|g| {
                    let body = g.body.as_ref()?;
                    (g.takes.len() == args.len()).then_some((g, body))
                })
            }
            _ => None,
        };
        let Some((g, body)) = callee else {
            return Expression::Apply(op.clone(), args);
        };
        // Each input first renamed apart, then given its argument: no
        // argument is caught by another input's name. An argument read
        // more than once, and more than a name or a constant, is bound
        // once by a `let` rather than written at each read: written at
        // each, the claim doubles at each level of calls.
        let mut written = body.clone();
        for (i, (p, _)) in g.takes.iter().enumerate() {
            let apart = Expression::Name(format!("{p}#in{depth}#{i}"));
            written = crate::expression::substitute(&written, p, &apart);
        }
        let mut bound = vec![];
        for (i, ((p, _), a)) in g.takes.iter().zip(&args).enumerate() {
            let apart = format!("{p}#in{depth}#{i}");
            let small = matches!(&a.body, Expression::Name(_)) || matches!(&a.body, Expression::Apply(_, xs) if xs.is_empty());
            match small || reads(&written, &apart) <= 1 {
                true => written = crate::expression::substitute(&written, &apart, &a.body),
                false => bound.push((apart, a.body.clone())),
            }
        }
        for (apart, value) in bound.into_iter().rev() {
            written = Expression::Apply(Op::Let, vec![plain(value), Arg { binds: vec![apart], body: written }]);
        }
        if size(&written) > self.settings.inlined {
            return Expression::Apply(op.clone(), args);
        }
        let Op::Call(f, _) = op else { unreachable!("a callee is called") };
        let mut on = on.to_vec();
        on.push(f.as_str());
        let inlined = self.inlined_in(&written, depth + 1, &on);
        match size(&inlined) > self.settings.inlined {
            true => Expression::Apply(op.clone(), args),
            false => inlined,
        }
    }

    /// Each claim of a function with no body a value given for it breaks
    /// (finding 39 F): read at what the given says it took, `_` not
    /// known, and what it gave. A claim the value cannot decide is quiet.
    fn givens_kept(&self, given: &crate::model::Given) -> Vec<Agreement> {
        let mut out = Vec::new();
        for (g, args, v) in &given.0 {
            let Some(f) = self.functions.get(g.as_str()) else {
                continue;
            };
            let mut values: BTreeMap<String, Value> = f
                .takes
                .iter()
                .zip(args)
                .filter_map(|((n, _), a)| a.clone().map(|a| (n.clone(), a)))
                .collect();
            values.insert(f.gives.0.clone(), v.clone());
            // Of a partial body: what some values of its `_` give (the
            // user's topic 2, E). Never silent.
            if f.body.as_ref().is_some_and(crate::holes::calls_hole) {
                let shown: Vec<String> = args
                    .iter()
                    .map(|a| a.as_ref().map_or("_".to_string(), print::value))
                    .collect();
                let row = format!("given {g}({}) -> {}", shown.join(", "), print::value(v));
                match args.iter().cloned().collect::<Option<Vec<Value>>>() {
                    Some(at) => match crate::holes::fit(&self.library, g, &at, v, &Default::default()) {
                        crate::holes::Fit::Fits => {}
                        crate::holes::Fit::Never(gave) => out.push(Agreement::Wrong {
                            code: A027,
                            why: format!("`{row}` is not what its partial body gives: whatever its `_` give, it gives {gave}"),
                        }),
                        crate::holes::Fit::Unknown(why) => out.push(Agreement::Unknown {
                            why: format!("whether its partial body gives `{row}`: {why}"),
                        }),
                    },
                    None => out.push(Agreement::Unknown {
                        why: format!("whether its partial body gives `{row}`: a `_` argument is not read against a partial body yet"),
                    }),
                }
            }
            for c in &f.claims {
                if let Ok(Value::Truth(false)) = self.eval_drawn(&self.exact, values.clone(), &c.holds) {
                    let shown: Vec<String> = args
                        .iter()
                        .map(|a| a.as_ref().map_or("_".to_string(), print::value))
                        .collect();
                    out.push(Agreement::Wrong {
                        code: A018,
                        why: format!(
                            "`given {g}({}) -> {}` breaks claim `{g}::{}`: the world given is one the model rules out",
                            shown.join(", "),
                            print::value(v),
                            c.name
                        ),
                    });
                }
            }
        }
        out
    }

    /// How the test at `at` plays the environment of the function `g`,
    /// when it says: the part `g` is of, by its whole path.
    fn world_of(&self, at: &Path, g: &str) -> Option<&crate::model::World> {
        let env = g.rsplit_once("::").map_or(g, |(p, _)| p);
        self.worlds.get(&(at.to_string(), env.to_string()))
    }

    /// What `body` can give at `row`, each function with no body giving
    /// any value its claims allow: on symbolic runs, and where those only
    /// sampled a number, by bounds and as linear facts.
    fn allowed(&self, calls: &Arc<Calls>, body: &Expression<Op>, row: &[(String, Value)], expected: &Value) -> Allowed {
        let values: BTreeMap<String, Value> = row.iter().cloned().collect();
        let explored = crate::symbolic::explore(calls, &vec![], &self.settings.symbolic.symbolic, &|exact: &Exact, _| eval(exact, &values, body));
        let mut whole = !explored.cut && explored.stuck.is_empty();
        let (mut can, mut may_not) = (false, false);
        let (mut claims, mut made) = (BTreeSet::new(), vec![]);
        for p in &explored.paths {
            let opaque = p.trace.iter().filter(|c| !c.body).map(|c| c.made.clone());
            made.extend(opaque);
            whole &= !p.sampled;
            if let Some(why) = &p.excluded {
                // Ruled out by a claim read false, not by one not read.
                whole &= !why.contains("has no value");
                continue;
            }
            match &p.outcome {
                Ok(v) => match matches(&explored.filled(p, v), expected) {
                    Ok(true) => can = true,
                    Ok(false) => may_not = true,
                    Err(_) => (can, may_not) = (true, true),
                },
                Err(Fault::Op(Undefined::Unknown(_) | Undefined::Budget(_))) => whole = false,
                // No value there: not what the row expects.
                Err(_) => may_not = true,
            }
        }
        for (g, _) in &made {
            if let Some(f) = self.functions.get(g.as_str()) {
                claims.extend(f.claims.iter().map(|c| format!("{g}::{}", c.name)));
            }
        }
        let gives = match (can, may_not) {
            (true, true) => Gives::Either,
            (true, false) if whole => Gives::Expected,
            (false, _) if whole => Gives::Other,
            // No run tried shows both: some values were only sampled.
            _ => match self.by_claims(calls, body, row, expected) {
                Some(true) if !may_not => Gives::Expected,
                Some(false) if !can => Gives::Other,
                _ => Gives::Either,
            },
        };
        Allowed { gives, claims, made }
    }

    /// Whether `body` gives `expected` at `row` whatever the claims allow
    /// (`Some(true)`), or never (`Some(false)`): by bounds, then as linear
    /// facts.
    fn by_claims(&self, calls: &Arc<Calls>, body: &Expression<Op>, row: &[(String, Value)], expected: &Value) -> Option<bool> {
        let bounds: BTreeMap<String, Bounds> = row.iter().map(|(n, v)| (n.clone(), Bounds::exactly(v))).collect();
        if let Ok(b) = eval(&Ranges { calls: calls.clone() }, &bounds, body) {
            if !b.may_fault {
                if !crate::simulation::lies_in(expected, &b.span) {
                    return Some(false);
                }
                if let (Some(yes), Value::Truth(want)) = (b.surely(), expected) {
                    return Some(yes == *want);
                }
            }
        }
        let Value::Truth(want) = expected else { return None };
        let at_row = row.iter().rev().try_fold(body.clone(), |e, (n, v)| Some(let_in(n, &constant(v)?, &e)))?;
        let nots = negations(&at_row);
        let shown = |ways: &[Expression<Op>]| ways.iter().any(|e| self.promised_calls(e));
        let (yes, no) = if *want { (vec![at_row], nots) } else { (nots, vec![at_row]) };
        if shown(&yes) {
            return Some(true);
        }
        shown(&no).then_some(false)
    }

    fn givens_used(
        &self,
        at: &Path,
        made: &[(String, Vec<Value>)],
        given: &crate::model::Given,
    ) -> Vec<(String, Agreement)> {
        let mut out = Vec::new();
        for (g, args, v) in &given.0 {
            let shown: Vec<String> = args
                .iter()
                .map(|a| a.as_ref().map_or("_".to_string(), print::value))
                .collect();
            let _ = v;
            let written = format!("{g}({})", shown.join(", "));
            let fits = |(h, at): &(String, Vec<Value>)| {
                h == g
                    && at.len() == args.len()
                    && at.iter().zip(args).all(|(v, a)| crate::symbolic::holds_unknown(v) || a.as_ref().is_none_or(|a| a == v))
            };
            // A given of a function with a body is M022: never here. A
            // replay's recording holds more than one scenario calls.
            let replayed = matches!(self.world_of(at, g), Some(crate::model::World::Replay(_)));
            let why = if made.iter().any(fits) || replayed {
                continue;
            } else {
                let made: Vec<String> = made
                    .iter()
                    .map(|(h, at)| format!("`{h}{}`", print::values(at)))
                    .collect();
                match made.is_empty() {
                    true => "the run calls no function with no body".to_string(),
                    false => format!("the run calls {}", made.join(", ")),
                }
            };
            out.push((
                written.clone(),
                Agreement::Wrong {
                    code: A015,
                    why: format!("`{written}` is given but never called: {why}"),
                },
            ));
        }
        out
    }
}

/// Each a way `e` is false: `!e`, and of `a == b` under its `let`s, one
/// side less than the other, which linear facts read.
fn negations(e: &Expression<Op>) -> Vec<Expression<Op>> {
    match e {
        Expression::Apply(Op::Let, args) if args.len() == 2 => negations(&args[1].body)
            .into_iter()
            .map(|body| Expression::Apply(Op::Let, vec![args[0].clone(), Arg { binds: args[1].binds.clone(), body }]))
            .collect(),
        Expression::Apply(Op::Equal, args) if args.len() == 2 => {
            let less = |a: usize, b: usize| Expression::Apply(Op::Less, vec![args[a].clone(), args[b].clone()]);
            vec![less(0, 1), less(1, 0)]
        }
        e => vec![Expression::Apply(Op::Not, vec![plain(e.clone())])],
    }
}

/// A number or truth as written; nothing for any other value.
fn constant(v: &Value) -> Option<Expression<Op>> {
    let op = match v {
        Value::Truth(b) => Op::Truth(*b),
        Value::Int(n) => Op::Int(n.clone()),
        Value::Real(q) => Op::Real(q.clone()),
        Value::Fixed(m, n) => Op::Fixed(*m, n.clone()),
        _ => return None,
    };
    Some(Expression::Apply(op, vec![]))
}

/// The names of `takes` with `values`, in order.
fn named(takes: &[(String, Type)], values: &[Value]) -> Vec<(String, Value)> {
    takes
        .iter()
        .map(|(n, _)| n.clone())
        .zip(values.iter().cloned())
        .collect()
}

/// Every way to take one value of each list, the first list slowest.
fn product<V: Clone>(lists: &[Vec<V>]) -> Vec<Vec<V>> {
    lists.iter().fold(vec![vec![]], |ways, list| {
        ways.into_iter()
            .flat_map(|way: Vec<V>| {
                list.iter()
                    .map(move |v| [way.clone(), vec![v.clone()]].concat())
            })
            .collect()
    })
}

/// `let name = value; body`.
fn let_in(name: &str, value: &Expression<Op>, body: &Expression<Op>) -> Expression<Op> {
    Expression::Apply(
        Op::Let,
        vec![
            plain(value.clone()),
            Arg {
                binds: vec![name.to_string()],
                body: body.clone(),
            },
        ],
    )
}

/// Whether `e` reads any of `names`, bound there or not.
fn reads_any(e: &Expression<Op>, names: &BTreeSet<&str>) -> bool {
    match e {
        Expression::Name(n) => names.contains(n.as_str()),
        Expression::Apply(_, args) => args.iter().any(|a| {
            a.binds.iter().any(|b| names.contains(b.as_str())) || reads_any(&a.body, names)
        }),
    }
}

/// How many numbers `range` holds, when that fits.
fn size_of_range(range: &Range) -> Option<usize> {
    let k: BigInt = &range.high - &range.low + 1;
    usize::try_from(k).ok().filter(|k| *k > 0)
}

/// The numbers of `range`, from its low end up.
fn num_iter(range: &Range) -> impl Iterator<Item = BigInt> + '_ {
    let mut next = range.low.clone();
    std::iter::from_fn(move || {
        (next <= range.high).then(|| {
            let n = next.clone();
            next += 1;
            n
        })
    })
}

/// `a && b && …`; `None` for none.
fn conjunction(all: impl Iterator<Item = Expression<Op>>) -> Option<Expression<Op>> {
    all.reduce(|a, b| Expression::Apply(Op::And, vec![plain(a), plain(b)]))
}

/// `low <= n && n <= high`.
fn in_range(n: &str, range: &Range) -> Expression<Op> {
    let int = |v: &BigInt| Expression::Apply(Op::Int(v.clone()), vec![]);
    let name = || Expression::Name(n.to_string());
    Expression::Apply(
        Op::And,
        vec![
            plain(Expression::Apply(
                Op::AtMost,
                vec![plain(int(&range.low)), plain(name())],
            )),
            plain(Expression::Apply(
                Op::AtMost,
                vec![plain(name()), plain(int(&range.high))],
            )),
        ],
    )
}

/// What `by invariant` reads of a loop: two claims, each with what it
/// reads, and the turn as `linear` reads it, what is carried a name.
struct Loop {
    start: (Vec<(String, Type)>, Expression<Op>),
    turn: (Vec<(String, Type)>, Expression<Op>),
    linear: (Vec<Expression<Op>>, Expression<Op>),
}

/// The two claims `by invariant` reads of the loop that is `f`'s body,
/// at `at`, each with what it reads. At the start: the claim of what the
/// loop starts from, `n` 0. On a turn: from what the loop carries, any
/// value that keeps the claim, `carrier` called (`model::invariants`),
/// with `0 <= n < xs.len()` under `by invariant n`, an `until` not yet
/// done: the claim of what it carries next, `n + 1`. Both true, every
/// turn keeps it to the end, where the loop gives what `f` gives (`n`
/// then `xs.len()`). `None` when a value the loop names is named as one
/// of `f`'s inputs.
fn loop_claims(
    at: &Path,
    f: &Function,
    c: &crate::model::Claim,
    library: &Arc<Calls>,
) -> Option<Loop> {
    let (q, gives) = (&f.gives.0, &f.gives.1);
    let claim = c.kept();
    let turns = c.invariant.as_ref()?.turns.as_ref();
    let name = |n: &str| Expression::Name(n.to_string());
    let int = |i: i64| Expression::Apply(Op::Int(BigInt::from(i)), vec![]);
    let apply = |op: Op, args: Vec<Expression<Op>>| {
        Expression::Apply(op, args.into_iter().map(plain).collect())
    };
    let types: BTreeMap<String, Type> = f.takes.iter().cloned().collect();
    let simulation = crate::simulation::Simulation {
        calls: library.clone(),
    };
    let (start, next, mut names, mut before) = match f.body.as_ref()? {
        Expression::Apply(Op::Fold, args) => {
            let (xs, start, next) = (&args[0].body, &args[1].body, &args[2]);
            let each = match crate::expression::check(&simulation, &types, xs)? {
                Type::Seq(t) | Type::Encoded(t) => *t,
                _ => return None,
            };
            let names = vec![(next.binds.first()?.clone(), each)];
            let mut before = vec![];
            if let Some(n) = turns {
                let length = apply(Op::Len, vec![xs.clone()]);
                before.push(apply(Op::AtMost, vec![int(0), name(n)]));
                before.push(apply(Op::Less, vec![name(n), length]));
            }
            (start, next, names, before)
        }
        Expression::Apply(Op::Until, args) => {
            let (start, done, next) = (&args[0].body, &args[1], &args[2]);
            if done.binds != next.binds {
                return None;
            }
            let not_done = apply(Op::Not, vec![done.body.clone()]);
            (start, next, vec![], vec![not_done])
        }
        _ => return None,
    };
    // What the loop carries, by the names its block binds.
    let labels = next.binds[names.len()..].to_vec();
    let carried_types = crate::simulation::carried(gives);
    if carried_types.len() != labels.len() {
        return None;
    }
    names.extend(labels.iter().cloned().zip(carried_types));
    let mut over = f.takes.clone();
    // The loop's value, the turns, and what it carries, under the call.
    over.push(names[0].clone());
    if let Some(n) = turns {
        over.push((n.clone(), Type::Int));
    }
    let clash = |n: &String| types.contains_key(n) || turns == Some(n) || n == "__next";
    if names.iter().any(|(n, _)| clash(n)) {
        return None;
    }
    // Any value it carries that keeps the claim.
    let mut args: Vec<Expression<Op>> = f.takes.iter().map(|(n, _)| name(n)).collect();
    args.extend(turns.map(|n| name(n)));
    let path = format!(
        "{}::{}",
        at.names[0],
        crate::model::carrier(&f.name, &c.name)
    );
    let carried = apply(Op::Call(path, crate::simulation::Site::default()), args);
    // The block's values, under the labels of what it carries.
    let next_given = match (gives, labels.as_slice()) {
        (_, [_]) => next.body.clone(),
        (Type::Record(r), _) => {
            let mut inner: BTreeMap<String, Type> = types.clone();
            inner.extend(names.iter().cloned());
            let Type::Record(tuple) = crate::expression::check(&simulation, &inner, &next.body)?
            else {
                return None;
            };
            let fields = tuple
                .fields
                .iter()
                .map(|(field, _)| apply(Op::Field(field.clone()), vec![name("__next")]))
                .collect();
            let_in("__next", &next.body, &apply(Op::Make(r.clone()), fields))
        }
        _ => return None,
    };
    let at_turns = |count: Expression<Op>, holds: Expression<Op>| match turns {
        Some(n) => let_in(n, &count, &holds),
        None => holds,
    };
    let at_start = at_turns(int(0), let_in(q, start, claim));
    let one_more = turns.map(|n| apply(Op::Add, vec![name(n), int(1)]));
    let after = let_in(
        q,
        &next_given,
        &match one_more {
            Some(count) => at_turns(count, claim.clone()),
            None => claim.clone(),
        },
    );
    // For `linear`: the claim of what is carried, a value of each label.
    let labelled = match (gives, labels.as_slice()) {
        (_, [one]) => name(one),
        (Type::Record(r), _) => apply(
            Op::Make(r.clone()),
            labels.iter().map(|l| name(l)).collect(),
        ),
        _ => return None,
    };
    let mut hypotheses = before.clone();
    hypotheses.push(at_turns(
        turns.map_or_else(|| int(0), |n| name(n)),
        let_in(q, &labelled, claim),
    ));
    let linear = (hypotheses, after.clone());
    let mut turn = match before.is_empty() {
        true => after,
        false => {
            let before = std::mem::take(&mut before)
                .into_iter()
                .reduce(|a, b| apply(Op::And, vec![a, b]))?;
            apply(Op::Or, vec![apply(Op::Not, vec![before]), after])
        }
    };
    // Each label, from the value carried.
    let one = labels.len() == 1;
    for label in labels.iter().rev() {
        let value = match one {
            true => name("__carried"),
            false => apply(Op::Field(label.clone()), vec![name("__carried")]),
        };
        turn = let_in(label, &value, &turn);
    }
    let turn = let_in("__carried", &carried, &turn);
    Some(Loop {
        start: (f.takes.clone(), at_start),
        turn: (over, turn),
        linear,
    })
}

/// `by invariant` shown, or why not: from its start and a turn.
fn kept(start: Agreement, turn: Agreement) -> Result<(), String> {
    let at = |at: &[(String, Value)]| {
        let shown: Vec<String> = at
            .iter()
            .map(|(n, v)| format!("{n} = {}", print::value(v)))
            .collect();
        shown.join(", ")
    };
    match (start, turn) {
        (Agreement::Holds, Agreement::Holds) => Ok(()),
        (Agreement::Fails { at: p, .. }, _) => {
            Err(format!("false at the loop's start, at {}", at(&p)))
        }
        (_, Agreement::Fails { at: p, .. }) => {
            Err(format!("a turn does not keep it, from {}", at(&p)))
        }
        (Agreement::Unknown { why }, _) => Err(format!("its start is not decided: {why}")),
        (_, Agreement::Unknown { why }) => Err(format!("a turn is not decided: {why}")),
        (Agreement::Endless { fault, .. }, _) => Err(format!(
            "its start is not decided: {}",
            fault.endless(None).unwrap_or_default()
        )),
        (_, Agreement::Endless { fault, .. }) => Err(format!(
            "a turn is not decided: {}",
            fault.endless(None).unwrap_or_default()
        )),
        // Never of a claim: only a row fails so, or is uncalled.
        (Agreement::Wrong { why, .. } | Agreement::Open { why }, _) | (_, Agreement::Wrong { why, .. } | Agreement::Open { why }) => Err(why),
        (Agreement::Uncalled { call, .. }, _) | (_, Agreement::Uncalled { call, .. }) => {
            Err(format!("`{call}` is not made"))
        }
    }
}

fn plain(body: Expression<Op>) -> Arg<Op> {
    Arg {
        binds: vec![],
        body,
    }
}

/// The finding of a comparison that does not hold.
/// `, given `sun::light::bright``: what a result by bounds assumed.
fn given(paths: &[String]) -> String {
    match paths.is_empty() {
        true => String::new(),
        false => {
            let each: Vec<String> = paths.iter().map(|p| format!("`{p}`")).collect();
            format!(", given {}", each.join(", "))
        }
    }
}

/// A hint for each comparison that holds given what a function with no
/// body promises (A010): nothing checked those claims, so the result
/// rests on them, and says so.
///
/// And one for each row of a test the claims leave open (A031): the model
/// does not decide it, and the system does.
pub fn hints(agreed: &[Agreed]) -> Vec<Hint> {
    agreed
        .iter()
        .filter_map(|a| {
            let (code, message) = match &a.agreement {
                Agreement::Holds if !a.given.is_empty() => (A010, format!("{} holds{}", a.against, given(&a.given))),
                Agreement::Open { why } => (A031, format!("{} is left to the system: {why}", a.against)),
                _ => return None,
            };
            Some(Hint { code, at: a.at.clone(), message })
        })
        .collect()
}

/// The last call to a function with no body the run made, where it
/// stopped: `` `App::drive(1, true)` ``.
fn last_call(log: &crate::simulation::Log) -> String {
    log.calls().last().map_or("a function with no body".to_string(), |(g, at)| format!("`{g}{}`", print::values(at)))
}

/// Paths as a finding lists them.
fn given_names(paths: &BTreeSet<String>) -> String {
    paths.iter().map(|p| format!("`{p}`")).collect::<Vec<_>>().join(", ")
}

/// Whether `e` gives `expected` with `values`, read of a measurement, each
/// function with no body it calls giving any value its claims allow: as a
/// row of a test is read (the user's C, 2026-12-23). The claims read.
pub(crate) fn settled(
    index: &Index,
    calls: &Arc<Calls>,
    settings: &Settings,
    values: &BTreeMap<String, Value>,
    e: &Expression<Op>,
    expected: &Value,
) -> (Gives, BTreeSet<String>) {
    let row: Vec<(String, Value)> = values.iter().map(|(n, v)| (n.clone(), v.clone())).collect();
    let allowed = Reading::new(index, calls.clone(), settings.clone()).allowed(calls, e, &row, expected);
    (allowed.gives, allowed.claims)
}

/// Whether the facts, in the names free in them, cannot all be true: as
/// linear facts, up to `splits` of their `||` read one side at a time.
fn never_together(mut facts: Vec<Expression<Op>>, splits: usize) -> bool {
    if crate::linear::clash(&facts) {
        return true;
    }
    let either = facts.iter().position(|e| matches!(e, Expression::Apply(Op::Or, _)));
    let Some(k) = either.filter(|_| splits > 0) else { return false };
    let Expression::Apply(_, sides) = facts.remove(k) else { return false };
    sides.into_iter().all(|side| {
        let mut facts = facts.clone();
        facts.push(side.body);
        never_together(facts, splits - 1)
    })
}

/// The claims that no result of `f`, a function with no body, keeps
/// together at `args`, `None` an input left free: shown as linear facts,
/// a claim of another function its claims call among them. None when not
/// shown.
pub(crate) fn clash(index: &Index, calls: &Arc<Calls>, settings: &Settings, f: &str, args: &[Option<Value>]) -> Option<BTreeSet<String>> {
    let reading = Reading::new(index, calls.clone(), settings.clone());
    let given = |(k, v): (usize, &Option<Value>)| match v {
        Some(v) => constant(v),
        None => Some(Expression::Name(format!("#{k}"))),
    };
    let args = args.iter().enumerate().map(given).collect::<Option<Vec<_>>>()?;
    let call = Expression::Apply(Op::Call(f.to_string(), crate::simulation::Site::default()), args.into_iter().map(plain).collect());
    let (mut said, mut named) = (Vec::new(), BTreeMap::new());
    reading.calls_said(&call, &mut named, &mut said);
    let clashes = |said: &[(String, Expression<Op>)]| {
        let facts = said.iter().map(|(_, e)| reading.worked(&reading.inlined(e, 0))).collect();
        never_together(facts, 6)
    };
    if !clashes(&said) {
        return None;
    }
    // Only those it takes: each left out that the clash stands without.
    for k in (0..said.len()).rev() {
        let one = said.remove(k);
        if !clashes(&said) {
            said.insert(k, one);
        }
    }
    Some(said.into_iter().map(|(c, _)| c).collect())
}

/// What the claims of the functions with no body a run calls allow it to
/// give, against what its row expects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gives {
    /// What the row expects, whatever they give.
    Expected,
    /// Never what it expects.
    Other,
    /// Neither shown.
    Either,
}

/// `Gives`, the claims read for it, and the calls its runs made.
struct Allowed {
    gives: Gives,
    claims: BTreeSet<String>,
    made: Vec<(String, Vec<Value>)>,
}

/// Each route `effects` lists, as written, and whether the run `exact`
/// kept keeps it (A023): the calls it made listed when not.
fn routes_kept(exact: &Exact, effects: &crate::model::Effects) -> Vec<(String, Agreement)> {
    let mut out = Vec::new();
    for r in &effects.1 {
        let written = print::route(&r.route, &|k| r.values.get(k).map_or("?".to_string(), print::value));
        let agreement = match exact.row_route(&r.route, &r.values) {
            Ok(Value::Truth(true)) => Agreement::Holds,
            Ok(_) => {
                let made: Vec<String> = exact
                    .log
                    .trace()
                    .iter()
                    .filter(|c| !c.body)
                    .map(|c| {
                        let args: Vec<String> = c.made.1.iter().map(print::value).collect();
                        format!("{}({})", c.made.0, args.join(", "))
                    })
                    .collect();
                let made = match made.is_empty() {
                    true => "none".to_string(),
                    false => made.join(", "),
                };
                Agreement::Wrong {
                    code: A023,
                    why: format!("the run breaks `{written}`; the calls to functions with no body it made, in order: {made}"),
                }
            }
            Err(Fault::Op(Undefined::Unknown(g))) => Agreement::Unknown {
                why: no_value(&g, None),
            },
            Err(_) => Agreement::Wrong {
                code: A023,
                why: format!("the run has no value, so `{written}` cannot be read of it"),
            },
        };
        out.push((written, agreement));
    }
    out
}

/// Each call `effects` lists, and whether the run whose calls `log`
/// kept made it, at least once, `_` any argument.
fn calls_made(
    log: &crate::simulation::Log,
    effects: &crate::model::Effects,
) -> Vec<(String, Agreement)> {
    let made = log.calls();
    effects
        .0
        .iter()
        .map(|(f, args)| {
            let written = print::effects(&crate::model::Effects(vec![(f.clone(), args.clone())], vec![]));
            let fits = |(g, at): &(String, Vec<Value>)| {
                g == f
                    && at.len() == args.len()
                    && at
                        .iter()
                        .zip(args)
                        .all(|(v, a)| a.as_ref().is_none_or(|a| a == v))
            };
            let agreement = match made.iter().any(fits) {
                true => Agreement::Holds,
                false => Agreement::Uncalled {
                    call: written.clone(),
                    made: made
                        .iter()
                        .map(|(g, at)| format!("`{g}{}`", print::values(at)))
                        .collect(),
                },
            };
            (written, agreement)
        })
        .collect()
}

/// Why a reading has no value, in words, for a finding: none for a value
/// not known (said by A007 and A014) or a name not read.
fn said(e: &Fault<Undefined>) -> Option<String> {
    match e {
        Fault::Op(Undefined::Unknown(_)) | Fault::Stuck => None,
        e => Some(crate::simulation::fault_said(e)),
    }
}

fn finding(a: &Agreed) -> Option<Finding> {
    let point = |at: &[(String, Value)]| {
        let shown: Vec<String> = at
            .iter()
            .map(|(n, v)| format!("{n} = {}", print::value(v)))
            .collect();
        match shown.is_empty() {
            true => "()".to_string(),
            false => shown.join(", "),
        }
    };
    // No value, and why when it is known (N3).
    let gives = |g: &Option<Value>| match g {
        Some(v) => print::value(v),
        None => "no value".to_string(),
    };
    let because = match &a.agreement {
        Agreement::Fails { gives: None, fault: Some(why), .. } => format!(": {why}"),
        _ => String::new(),
    };
    let (code, message): (Code, String) = match &a.agreement {
        // Left to the system: a hint, no finding (A031).
        Agreement::Holds | Agreement::Open { .. } => return None,
        Agreement::Unknown { why } => (A007, format!("{}: unknown, {why}", a.against)),
        Agreement::Endless { at, fault } => {
            let here = Some(a.at.to_string());
            let why = fault.endless(here.as_deref()).unwrap_or_default();
            (A013, format!("{}: unknown, at {}, {why}", a.against, point(at)))
        }
        Agreement::Wrong { code, why } => (*code, format!("{}: {why}", a.against)),
        Agreement::Uncalled { call: _, made } => {
            let made = match made.is_empty() {
                true => "it calls no function with no body".to_string(),
                false => format!("it calls {}", made.join(", ")),
            };
            (
                A011,
                format!("{}: the run does not make it; {made}", a.against),
            )
        }
        Agreement::Fails { .. } if a.against.contains(" against record claim `") => (
            A012,
            a.against
                .replace(" against record claim ", " breaks record claim "),
        ),
        Agreement::Fails { at, gives: g, fault: _ } => {
            let against = &a.against;
            if a.at.names.len() == 4 {
                match g {
                    Some(_) => (A005, format!("false at {}", point(at))),
                    None => (A005, format!("no value at {}{because}", point(at))),
                }
            } else if against == "its claims together" {
                (A004, "no value keeps all its claims".to_string())
            } else if against.contains(" against claim") {
                (
                    A003,
                    format!("{against}: false at {}, giving {}{because}", point(at), gives(g)),
                )
            } else if crate::model::Fact::is_named(against) {
                (
                    A002,
                    format!("{against}: the body gives {} at {}{because}", gives(g), point(at)),
                )
            } else {
                let none = if g.is_none() {
                    ", where it has no value"
                } else {
                    ""
                };
                (
                    A001,
                    format!("the body breaks {against} at {}{none}{because}", point(at)),
                )
            }
        }
    };
    Some(Finding {
        code,
        at: a.at.clone(),
        message: format!("{message}{}", given(&a.given)),
    })
}

/// The contract and law of a comparison of a contract's claim,
/// `part::f::Contract::law`.
fn law_of(a: &Agreed) -> Option<(&str, &str)> {
    match a.at.names.as_slice() {
        [_, _, contract, law] if a.against == CONTRACT => Some((contract, law)),
        _ => None,
    }
}

/// What agree says a contract's claim is compared against.
const CONTRACT: &str = "every value of what it reads";

/// The comparisons of the law of `a`'s contract, each impl's, when there
/// are two or more and every one fails: the law, not each impl, is then
/// what to look at (finding 10b).
fn broken_everywhere<'a>(agreed: &'a [Agreed], law: (&str, &str)) -> Option<Vec<&'a Agreed>> {
    let all: Vec<&Agreed> = agreed.iter().filter(|a| law_of(a) == Some(law)).collect();
    let fails = all
        .iter()
        .all(|a| matches!(a.agreement, Agreement::Fails { .. }));
    (all.len() >= 2 && fails).then_some(all)
}

fn everywhere_broken(agreed: &[Agreed], a: &Agreed) -> bool {
    law_of(a).is_some_and(|law| broken_everywhere(agreed, law).is_some())
}

/// One A005 for each contract's claim every impl breaks, at the
/// contract, listing where each breaks it.
fn laws_broken_everywhere(agreed: &[Agreed]) -> Vec<Finding> {
    let laws: BTreeSet<(&str, &str)> = agreed.iter().filter_map(law_of).collect();
    let mut findings = Vec::new();
    for law in laws {
        let Some(all) = broken_everywhere(agreed, law) else {
            continue;
        };
        let each: Vec<String> = all
            .iter()
            .filter_map(|a| {
                finding(a).map(|f| format!("`{}::{}` {}", a.at.names[0], a.at.names[1], f.message))
            })
            .collect();
        findings.push(Finding {
            code: A005,
            at: Path::to(&[law.0, law.1]),
            message: format!(
                "every impl of `{}` breaks it: {}; the claim, or every impl, is to look at",
                law.0,
                each.join("; ")
            ),
        });
    }
    findings
}

/// What the model makes of a point a Rust test of a claim is to run at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Stands {
    /// The claim is true there: the code written must keep it.
    Holds,
    /// It reads what no body gives: only the code says.
    Open,
    /// No value to take: it breaks a claim of a record it holds, or the
    /// function gives none there.
    Out,
}

/// The model's bodies, run at the points of the Rust tests of claims.
pub(crate) struct Points<'m> {
    records: BTreeMap<&'m str, &'m crate::model::Record>,
    exact: Exact,
}

impl<'m> Points<'m> {
    /// `None` for a model whose calls cannot be read (`check` says why).
    pub(crate) fn of(model: &'m Model) -> Option<Points<'m>> {
        let library = calls(model).ok()?;
        Some(Points {
            records: Index::of(model).records,
            exact: Exact { calls: Arc::new(library), log: Default::default(), run: Default::default() },
        })
    }

    /// The claim `holds` of `f`, at `point` of what it takes. Of a
    /// function with no body, only whether it is a point to take.
    pub(crate) fn stands(&self, f: &Function, holds: &Expression<Op>, point: &[Value]) -> Stands {
        let broken = |v: &Value| record_claims(&self.records, &self.exact, v).iter().any(|(_, _, a)| matches!(a, Agreement::Fails { .. }));
        if point.iter().any(broken) {
            return Stands::Out;
        }
        let Some(body) = &f.body else { return Stands::Open };
        let mut values: BTreeMap<String, Value> = f.takes.iter().map(|(n, _)| n.clone()).zip(point.iter().cloned()).collect();
        let open = |e: &Fault<Undefined>| matches!(e, Fault::Op(Undefined::Unknown(_)));
        match eval(&self.exact, &values, body) {
            Ok(gave) => _ = values.insert(f.gives.0.clone(), gave),
            Err(e) if open(&e) => return Stands::Open,
            Err(_) => return Stands::Out,
        }
        match eval(&self.exact, &values, holds) {
            Ok(Value::Truth(true)) => Stands::Holds,
            Err(e) if open(&e) => Stands::Open,
            _ => Stands::Out,
        }
    }
}

/// Each record in `v`, at any depth, against each of its claims, read
/// of it as `self`: the claim's path (`Span::ordered`), the record's
/// value, and whether it holds there (finding 10b).
pub(crate) fn record_claims(
    records: &BTreeMap<&str, &crate::model::Record>,
    exact: &Exact,
    v: &Value,
) -> Vec<(String, Value, Agreement)> {
    let (record, inner): (Option<&str>, Vec<&Value>) = match v {
        Value::Record(r, fields) => (Some(&r.name), fields.iter().collect()),
        Value::Partial(r, fields) => (Some(&r.name), fields.iter().flatten().collect()),
        Value::Variant(_, _, held) => (None, held.iter().collect()),
        Value::Seq(_, held) => (None, held.iter().collect()),
        _ => (None, vec![]),
    };
    let mut out = Vec::new();
    let claims = record.and_then(|r| records.get(r).map(|rec| (r, &rec.claims)));
    if let Some((r, claims)) = claims {
        for c in claims {
            let values = BTreeMap::from([("self".to_string(), v.clone())]);
            let agreement = match eval(exact, &values, &c.holds) {
                Ok(Value::Truth(true)) => Agreement::Holds,
                Err(Fault::Op(Undefined::Unknown(g))) => Agreement::Unknown {
                    why: no_value(&g, None),
                },
                Err(Fault::Op(e @ Undefined::EndlessRepeat { .. })) => {
                    endless(&[("self".to_string(), v.clone())], &e)
                }
                Err(Fault::Op(Undefined::Budget(why))) => Agreement::Unknown { why },
                // False, or no value: a claim with none does not hold.
                other => Agreement::Fails {
                    at: vec![("self".to_string(), v.clone())],
                    gives: None,
                    fault: other.err().as_ref().and_then(said),
                },
            };
            out.push((format!("{r}::{}", c.name), v.clone(), agreement));
        }
    }
    for w in inner {
        out.extend(record_claims(records, exact, w));
    }
    out
}

/// A record a body makes: its `Make`, the `let`s around it (outermost
/// first), the conditions of the `if`s it is under, and, when it reads
/// a name bound otherwise (a `match` arm, a loop), that name.
struct Made {
    record: crate::simulation::Record,
    make: Expression<Op>,
    lets: Vec<(String, Expression<Op>)>,
    guards: Vec<Expression<Op>>,
    bound: Option<String>,
}

/// Each record `e` makes but does not give: one it gives is read as
/// what the function gives (`gives`, the record of what it gives, and
/// `tail`, whether `e` is what it gives).
fn constructions(
    e: &Expression<Op>,
    gives: Option<&str>,
    tail: bool,
    lets: &[(String, Expression<Op>)],
    guards: &[Expression<Op>],
    bound: &BTreeSet<String>,
    out: &mut Vec<Made>,
) {
    let Expression::Apply(op, args) = e else {
        return;
    };
    let names = |e: &Expression<Op>| -> Option<String> {
        bound
            .iter()
            .find(|n| reads_any(e, &BTreeSet::from([n.as_str()])))
            .cloned()
    };
    match (op, args.as_slice()) {
        (Op::Make(r), _) => {
            if !(tail && gives == Some(r.name.as_str())) {
                out.push(Made {
                    record: r.clone(),
                    make: e.clone(),
                    lets: lets.to_vec(),
                    guards: guards.to_vec(),
                    bound: names(e),
                });
            }
            for a in args {
                constructions(&a.body, gives, false, lets, guards, bound, out);
            }
        }
        (Op::Let, [value, body]) if value.binds.is_empty() && body.binds.len() == 1 => {
            constructions(&value.body, gives, false, lets, guards, bound, out);
            let mut inner = lets.to_vec();
            inner.push((body.binds[0].clone(), value.body.clone()));
            // A name bound again is the `let`'s, no longer a match's.
            let mut bound = bound.clone();
            bound.remove(&body.binds[0]);
            constructions(&body.body, gives, tail, &inner, guards, &bound, out);
        }
        (Op::If, [c, yes, no]) => {
            constructions(&c.body, gives, false, lets, guards, bound, out);
            let mut on = guards.to_vec();
            on.push(c.body.clone());
            constructions(&yes.body, gives, tail, lets, &on, bound, out);
            let mut off = guards.to_vec();
            off.push(Expression::Apply(Op::Not, vec![plain(c.body.clone())]));
            constructions(&no.body, gives, tail, lets, &off, bound, out);
        }
        _ => {
            for (i, a) in args.iter().enumerate() {
                let mut bound = bound.clone();
                bound.extend(a.binds.iter().cloned());
                // A `match` gives what its arms give.
                let tail = tail && matches!(op, Op::Match(_)) && i > 0;
                constructions(&a.body, gives, tail, lets, guards, &bound, out);
            }
        }
    }
}

/// The values a row's world holds: what each function with no body
/// was given and gave, and the calls its `then` lists.
fn world_values<'e>(
    given: &'e crate::model::Given,
    effects: &'e crate::model::Effects,
) -> Vec<(String, &'e Value)> {
    let mut values = Vec::new();
    for (g, args, v) in &given.0 {
        values.extend(args.iter().flatten().map(|a| (format!("{g}(…)"), a)));
        values.push((format!("{g}()"), v));
    }
    for (g, args) in &effects.0 {
        values.extend(args.iter().flatten().map(|a| (format!("{g}(…)"), a)));
    }
    values
}

/// What has no value, for messages: `` `a::b` ``, or for a record's
/// `..`, the fields its model does not state.
/// Why a comparison is unknown when a run had no value for `g`: at some
/// of `tried` points, or here. An `all` over a type no run goes through
/// is said as such (the user's quantifier, D).
fn no_value(g: &str, tried: Option<usize>) -> String {
    match (g.strip_prefix("all … : "), tried) {
        (Some(types), Some(n)) => format!(
            "no value drawn for its `all` breaks it at the {n} points tried, and `all` over {types} is not read through every value"
        ),
        (Some(types), None) => format!(
            "no value drawn for its `all` breaks it here, and `all` over {types} is not read through every value"
        ),
        (None, Some(n)) => format!("no value for {} at some of the {n} points tried", unstated(&g)),
        (None, None) => format!("no value for {} here", unstated(&g)),
    }
}

fn unstated(g: &impl std::fmt::Display) -> String {
    let g = g.to_string();
    match g.strip_suffix(&format!("::{}", crate::model::REST)) {
        Some(r) => format!("the fields of `{r}` the model does not state (`..`)"),
        None => format!("`{g}`"),
    }
}

/// Three gaps a model can have that no comparison shows (finding 45 J6):
/// an enum case no body makes while bodies make others (A019); a
/// failure a body turns into an ordinary value, with no row or claim
/// on it (A020); an input a body never reads (A021).
fn static_gaps(model: &Model) -> Vec<Finding> {
    let mut out = routes_unreached(model);
    // A028: a use that changes nothing (the user's go on `use`, A).
    for part in &model.parts {
        for message in &part.idle_uses {
            out.push(Finding {
                code: A028,
                at: Path::to(&[&part.name]),
                message: message.clone(),
            });
        }
    }
    // What each body makes: each enum's cases, and the first function
    // that makes each.
    let mut made: BTreeMap<String, BTreeMap<usize, String>> = BTreeMap::new();
    for part in &model.parts {
        for f in &part.functions {
            let Some(body) = &f.body else { continue };
            let at = Path::to(&[&part.name, &f.name]).to_string();
            walk(body, &mut |e| {
                if let Expression::Apply(Op::Variant(en, i), _) = e {
                    made.entry(en.name.clone())
                        .or_default()
                        .entry(*i)
                        .or_insert_with(|| at.clone());
                }
            });
        }
    }
    // What the world gives: an enum a function with no body gives, or
    // holds in what it gives, is made by it too.
    let mut given_by_world: BTreeSet<String> = BTreeSet::new();
    for part in &model.parts {
        for f in part.functions.iter().filter(|f| f.body.is_none()) {
            enums_in(&f.gives.1, &mut given_by_world, 0);
        }
    }
    for part in &model.parts {
        // The world's enums, and std's (what users make of them), aside.
        let std = part.file.as_deref().is_some_and(|f| f.starts_with("std/"));
        // A part's `Parts` enum names parts: no body need make each.
        if part.kind == crate::model::Kind::Environment || std || crate::parse::is_parts_part(model, part) {
            continue;
        }
        for en in &part.enums {
            let Some(cases) = made.get(&en.name) else { continue };
            if !en.params.is_empty() || given_by_world.contains(&en.name) {
                continue;
            }
            let some: Vec<String> = cases
                .iter()
                .map(|(i, f)| format!("`{}::{}` (in `{f}`)", en.name, en.variants[*i].0))
                .collect();
            for (i, (v, _)) in en.variants.iter().enumerate() {
                if !cases.contains_key(&i) {
                    out.push(Finding {
                        code: A019,
                        at: Path::to(&[&en.name]),
                        message: format!(
                            "`{}::{v}` is never made: bodies make {}, and none makes `{}::{v}`",
                            en.name,
                            some.join(", "),
                            en.name
                        ),
                    });
                }
            }
        }
    }
    for part in &model.parts {
        if part.kind == crate::model::Kind::Environment {
            continue;
        }
        for f in &part.functions {
            let Some(body) = &f.body else { continue };
            let at = Path::to(&[&part.name, &f.name]);
            // A021: an input the body never reads.
            let read = crate::expression::free(body);
            // `self` of a function an `impl` names: the contract asks for
            // it, as Rust never warns of an unread `self`.
            let asked = part.implements.iter().any(|i| i.functions.contains(&f.name));
            for (n, _) in &f.takes {
                if !n.starts_with('_') && !read.contains(n) && !(asked && n == "self") {
                    out.push(Finding {
                        code: A021,
                        at: at.clone(),
                        message: format!(
                            "`{n}` is taken by `{at}` and never read by its body: what it is for is only in words; name it `_{n}` if that is meant"
                        ),
                    });
                }
            }
            // A020: a failure turned into an ordinary value. Not in a test
            // of an `evals` block: telling a failure is what its `then` is for.
            if carries_failure(&f.gives.1) || part.tests.contains(&f.name) {
                continue;
            }
            let mut dropped: Vec<(String, String)> = Vec::new();
            failures_dropped(body, &BTreeMap::new(), &mut dropped);
            for (g, arm) in dropped {
                let tried = f.facts.iter().any(|e| {
                    e.given.0.iter().any(|(h, _, v)| {
                        *h == g && matches!(v, Value::Variant(en, i, _) if en.variants.get(*i).is_some_and(|(n, _)| n == "Err"))
                    })
                }) || f.claims.iter().any(|c| calls_in(&c.holds).contains(&g));
                if tried {
                    continue;
                }
                out.push(Finding {
                    code: A020,
                    at: at.clone(),
                    message: format!(
                        "`{at}` calls `{g}`, which can fail, and gives {}, which has no failure: the `Err` arm gives {arm}; give a fact where `{g}` fails, or a claim on it",
                        print::type_(&f.gives.1)
                    ),
                });
            }
        }
    }
    out
}

/// The enums a value of `t` may hold, a few levels down.
fn enums_in(t: &Type, out: &mut BTreeSet<String>, depth: usize) {
    if depth > 6 {
        return;
    }
    match t {
        Type::Enum(e) => {
            // Each instance's cases read, its arguments put in:
            // `Result<Verdict, _>` and `Result<Answer, _>` hold different
            // enums.
            out.insert(e.name.clone());
            for (_, ts) in &e.variants {
                for t in ts {
                    enums_in(t, out, depth + 1);
                }
            }
        }
        Type::Record(r) => {
            for (_, t) in &r.fields {
                enums_in(t, out, depth + 1);
            }
        }
        Type::Seq(t) | Type::Encoded(t) => enums_in(t, out, depth + 1),
        _ => {}
    }
}

/// Each expression of `e`, outside in.
fn walk(e: &Expression<Op>, visit: &mut dyn FnMut(&Expression<Op>)) {
    visit(e);
    if let Expression::Apply(_, args) = e {
        for a in args {
            walk(&a.body, visit);
        }
    }
}

/// The lengths and number fields of inputs an `as` and its premises
/// read (A029), each read as a name of its own: `xs.len()`, `r.count`.
#[derive(Default)]
struct Atoms {
    /// Each: as written, its name, its type.
    names: Vec<(String, String, Type)>,
}

impl Atoms {
    fn abstracted(&mut self, e: &Expression<Op>, types: &BTreeMap<String, Type>) -> Expression<Op> {
        let Expression::Apply(op, args) = e else { return e.clone() };
        let atom = match (op, args.as_slice()) {
            (Op::Len, [a]) if a.binds.is_empty() => {
                matches!(path_type(&a.body, types), Some(Type::Seq(_) | Type::Encoded(_))).then_some(Type::Int)
            }
            (Op::Field(_), [a]) if a.binds.is_empty() => {
                path_type(e, types).filter(|t| matches!(t, Type::Int | Type::Machine(_)))
            }
            _ => None,
        };
        if let Some(t) = atom {
            let written = crate::print::sim(e);
            let k = match self.names.iter().position(|(w, _, _)| *w == written) {
                Some(k) => k,
                None => {
                    self.names.push((written, format!("as\u{b7}{}", self.names.len()), t));
                    self.names.len() - 1
                }
            };
            return Expression::Name(self.names[k].1.clone());
        }
        let args = args
            .iter()
            .map(|a| Arg {
                binds: a.binds.clone(),
                body: self.abstracted(&a.body, types),
            })
            .collect();
        Expression::Apply(op.clone(), args)
    }
}

/// The type of an input or a field path from one, `r.items`.
fn path_type(e: &Expression<Op>, types: &BTreeMap<String, Type>) -> Option<Type> {
    match e {
        Expression::Name(n) => types.get(n).cloned(),
        Expression::Apply(Op::Field(f), args) if args.len() == 1 && args[0].binds.is_empty() => {
            match path_type(&args[0].body, types)? {
                Type::Record(r) => r.field(f).map(|(_, t)| t.clone()),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The narrowing casts of `e` (A029): each `x as T` to a machine type,
/// with the `if` tests that lead to it (`!t` in an `else`), where `x`
/// and the tests read only `inputs`, no name bound on the way.
fn casts_in(
    e: &Expression<Op>,
    guards: &[Expression<Op>],
    inputs: &BTreeSet<String>,
    out: &mut Vec<(crate::simulation::Machine, Expression<Op>, Vec<Expression<Op>>)>,
) {
    let Expression::Apply(op, args) = e else { return };
    let reads_inputs = |x: &Expression<Op>| crate::expression::free(x).is_subset(inputs);
    if let (Op::As(Some(m)), [x]) = (op, args.as_slice()) {
        if x.binds.is_empty() && reads_inputs(&x.body) {
            // A test that reads a name bound on the way says nothing of
            // the inputs: left out, which only weakens what is shown.
            let guards = guards.iter().filter(|g| reads_inputs(g)).cloned().collect();
            out.push((*m, x.body.clone(), guards));
        }
    }
    match (op, args.as_slice()) {
        (Op::If, [test, then, otherwise]) if test.binds.is_empty() => {
            casts_in(&test.body, guards, inputs, out);
            let mut on = guards.to_vec();
            on.push(test.body.clone());
            casts_in(&then.body, &on, inputs, out);
            let mut off = guards.to_vec();
            off.push(Expression::Apply(Op::Not, vec![plain(test.body.clone())]));
            casts_in(&otherwise.body, &off, inputs, out);
        }
        _ => {
            for a in args {
                // A name bound here may hide an input: what reads it is
                // left out (`reads_inputs` sees the bound name as free).
                let inner: BTreeSet<String> = inputs.iter().filter(|n| !a.binds.contains(n)).cloned().collect();
                casts_in(&a.body, guards, &inner, out);
            }
        }
    }
}

/// The functions `e` calls, written in it.
/// A022: a route claim counting a function that no body its function
/// reaches calls. Its count is always 0 (dry run, choice C2).
fn routes_unreached(model: &Model) -> Vec<Finding> {
    let mut bodies: BTreeMap<String, &Expression<Op>> = BTreeMap::new();
    for part in &model.parts {
        for f in &part.functions {
            if let Some(b) = &f.body {
                bodies.insert(Path::to(&[&part.name, &f.name]).to_string(), b);
            }
        }
    }
    let reach = |from: &Expression<Op>| {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut todo: Vec<String> = calls_in(from).into_iter().collect();
        while let Some(f) = todo.pop() {
            if seen.insert(f.clone()) {
                if let Some(b) = bodies.get(&f) {
                    todo.extend(calls_in(b));
                }
            }
        }
        seen
    };
    let mut out = Vec::new();
    for part in &model.parts {
        for f in &part.functions {
            let Some(body) = &f.body else { continue };
            let at = Path::to(&[&part.name, &f.name]);
            let reached = reach(body);
            for c in &f.claims {
                let mut named: BTreeSet<String> = BTreeSet::new();
                walk(&c.holds, &mut |e| match e {
                    Expression::Apply(Op::Route(r), _) => named.extend(r.names().into_iter().map(String::from)),
                    Expression::Apply(Op::Calls(g), _) => _ = named.insert(g.clone()),
                    _ => {}
                });
                for g in named.iter().filter(|g| !reached.contains(*g)) {
                    out.push(Finding {
                        code: A022,
                        at: at.then(&c.name),
                        message: format!(
                            "claim `{}` counts the calls of `{g}`, and no body `{at}` reaches calls it: its count is always 0",
                            c.name
                        ),
                    });
                }
            }
        }
    }
    out
}

fn calls_in(e: &Expression<Op>) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    walk(e, &mut |e| {
        if let Expression::Apply(Op::Call(f, _), _) = e {
            found.insert(f.clone());
        }
    });
    found
}

/// Whether a value of `t` can hold a failure: a `Result`, in it however
/// deep.
fn carries_failure(t: &Type) -> bool {
    match t {
        // `Exit` (std) is a program's failure as `Result` is a call's.
        Type::Enum(e) => e.name == "Result" || e.name == "Exit" || e.variants.iter().any(|(_, ts)| ts.iter().any(carries_failure)),
        Type::Record(r) => r.fields.iter().any(|(_, t)| carries_failure(t)),
        Type::Seq(t) | Type::Encoded(t) => carries_failure(t),
        _ => false,
    }
}

/// Each `match` on a `Result` a call gave, directly or through a `let`,
/// whose `Err` arm gives a value that is no failure: the call, and that
/// arm as written.
fn failures_dropped(
    e: &Expression<Op>,
    lets: &BTreeMap<String, String>,
    out: &mut Vec<(String, String)>,
) {
    let Expression::Apply(op, args) = e else { return };
    match op {
        Op::Match(en) if en.name == "Result" => {
            let called = match args.first().map(|a| &a.body) {
                Some(Expression::Apply(Op::Call(g, _), _)) => Some(g.clone()),
                Some(Expression::Name(n)) => lets.get(n).cloned(),
                _ => None,
            };
            let err = en.variants.iter().position(|(n, _)| n == "Err");
            if let (Some(g), Some(k)) = (called, err) {
                // In a function whose result holds no failure, whatever
                // the arm gives is dropped there, or later.
                if let Some(arm) = args.get(1 + k) {
                    out.push((g, format!("`{}`", print::sim(&arm.body))));
                }
            }
        }
        Op::Let => {
            if let [value, body] = args.as_slice() {
                failures_dropped(&value.body, lets, out);
                let mut inner = lets.clone();
                if let (Expression::Apply(Op::Call(g, _), _), [x]) = (&value.body, body.binds.as_slice()) {
                    inner.insert(x.clone(), g.clone());
                } else {
                    for x in &body.binds {
                        inner.remove(x);
                    }
                }
                failures_dropped(&body.body, &inner, out);
                return;
            }
        }
        _ => {}
    }
    for a in args {
        let mut inner = lets.clone();
        for x in &a.binds {
            inner.remove(x);
        }
        failures_dropped(&a.body, &inner, out);
    }
}

/// The tests of the `if`s in `e` that compare two numbers, each once,
/// outside any binding (finding 46 E18).
fn if_tests(e: &Expression<Op>, out: &mut Vec<Expression<Op>>) {
    let Expression::Apply(op, args) = e else { return };
    if let (Op::If, [test, ..]) = (op, args.as_slice()) {
        if test.binds.is_empty()
            && matches!(&test.body, Expression::Apply(Op::Less | Op::AtMost, _))
            && !out.contains(&test.body)
        {
            out.push(test.body.clone());
        }
    }
    for a in args.iter().filter(|a| a.binds.is_empty()) {
        if_tests(&a.body, out);
    }
}

/// `!(a < b)` as `b <= a`, `!(a <= b)` as `b < a`.
fn negated(test: &Expression<Op>) -> Option<Expression<Op>> {
    let Expression::Apply(op, args) = test else { return None };
    let [a, b] = args.as_slice() else { return None };
    let flipped = match op {
        Op::Less => Op::AtMost,
        Op::AtMost => Op::Less,
        _ => return None,
    };
    Some(Expression::Apply(flipped, vec![b.clone(), a.clone()]))
}

/// `holds` shown by linear facts on each side of its first `if` on a
/// comparison: where the test is true with the `if` read as its first
/// branch, and where it is false as its second (finding 46 E18).
fn sides_hold(facts: &[Expression<Op>], holds: &Expression<Op>) -> bool {
    let mut tests = vec![];
    if_tests(holds, &mut tests);
    let Some(test) = tests.first() else { return false };
    let Some(other) = negated(test) else { return false };
    let shown = [(test.clone(), 1), (other, 2)].into_iter().all(|(side, branch)| {
        let mut known = facts.to_vec();
        known.push(side);
        crate::linear::holds(&known, &taken(holds, test, branch))
    });
    shown
}

/// `e` with each `if` on `test` read as its branch `branch`.
fn taken(e: &Expression<Op>, test: &Expression<Op>, branch: usize) -> Expression<Op> {
    let Expression::Apply(op, args) = e else { return e.clone() };
    if let (Op::If, [t, ..]) = (op, args.as_slice()) {
        if t.binds.is_empty() && t.body == *test {
            return taken(&args[branch].body, test, branch);
        }
    }
    Expression::Apply(
        op.clone(),
        args.iter()
            .map(|a| Arg {
                binds: a.binds.clone(),
                body: taken(&a.body, test, branch),
            })
            .collect(),
    )
}

/// The values one step smaller than `v`, of its type: a sequence with
/// one value fewer, a tree replaced by a tree it holds (the nearest, at
/// any depth), or one part of it made one step smaller. Texts and
/// numbers are kept: they are what ties the inputs of a row.
fn shrinks(v: &Value) -> Vec<Value> {
    // The nearest trees of enum `name` under `v`, not `v` itself.
    fn inner(v: &Value, name: &str, out: &mut Vec<Value>) {
        let held: Vec<&Value> = match v {
            Value::Seq(_, xs) | Value::Variant(_, _, xs) | Value::Record(_, xs) => xs.iter().collect(),
            Value::Partial(_, xs) => xs.iter().flatten().collect(),
            _ => vec![],
        };
        for x in held {
            match x {
                Value::Variant(e, ..) if e.name == name => {
                    if !out.contains(x) {
                        out.push(x.clone());
                    }
                }
                _ => inner(x, name, out),
            }
        }
    }
    let mut out = Vec::new();
    match v {
        Value::Seq(t, xs) => {
            for i in 0..xs.len() {
                let mut ys = xs.clone();
                ys.remove(i);
                out.push(Value::Seq(t.clone(), ys));
            }
            for (i, x) in xs.iter().enumerate() {
                for y in shrinks(x) {
                    let mut ys = xs.clone();
                    ys[i] = y;
                    out.push(Value::Seq(t.clone(), ys));
                }
            }
        }
        Value::Variant(e, i, held) => {
            inner(v, &e.name, &mut out);
            for (k, x) in held.iter().enumerate() {
                for y in shrinks(x) {
                    let mut ys = held.clone();
                    ys[k] = y;
                    out.push(Value::Variant(e.clone(), *i, ys));
                }
            }
        }
        Value::Record(r, fields) => {
            for (k, x) in fields.iter().enumerate() {
                for y in shrinks(x) {
                    let mut ys = fields.clone();
                    ys[k] = y;
                    out.push(Value::Record(r.clone(), ys));
                }
            }
        }
        _ => {}
    }
    let mut each = Vec::new();
    for v in out {
        if !each.contains(&v) {
            each.push(v);
        }
    }
    each
}

/// Each value of type `t` in `v`, `v` itself first, at any depth.
fn parts_of(v: &Value, t: &Type, exact: &Exact, out: &mut Vec<Value>) {
    if crate::expression::Reading::has_type(exact, v, t) && !out.contains(v) {
        out.push(v.clone());
    }
    match v {
        Value::Seq(_, xs) | Value::Variant(_, _, xs) | Value::Record(_, xs) => {
            for x in xs {
                parts_of(x, t, exact, out);
            }
        }
        Value::Partial(_, xs) => {
            for x in xs.iter().flatten() {
                parts_of(x, t, exact, out);
            }
        }
        _ => {}
    }
}

/// Whether `e` calls a stand-in's method, `S.Standard.gives`: a body read
/// once for every type, whose instances at real types are read apart.
fn calls_stub(e: &Expression<Op>) -> bool {
    match e {
        Expression::Name(_) => false,
        Expression::Apply(Op::Call(f, _), _) if crate::generic::is_stub(f.rsplit("::").next().unwrap_or(f)) => true,
        Expression::Apply(_, args) => args.iter().any(|a| calls_stub(&a.body)),
    }
}

/// `e` with each `all` read as its body, its names renamed apart and
/// free, as inputs are: where linear facts show it for every value of
/// its free names, it holds for all.
fn without_every(e: &Expression<Op>) -> Expression<Op> {
    fn apart(e: &Expression<Op>, k: &mut usize) -> Expression<Op> {
        match e {
            Expression::Apply(Op::Every(_), args) if args.len() == 1 => {
                let mut body = args[0].body.clone();
                for n in &args[0].binds {
                    *k += 1;
                    body = crate::expression::substitute(&body, n, &Expression::Name(format!("{n}#all{k}")));
                }
                apart(&body, k)
            }
            Expression::Apply(op, args) => Expression::Apply(
                op.clone(),
                args.iter()
                    .map(|a| Arg { binds: a.binds.clone(), body: apart(&a.body, k) })
                    .collect(),
            ),
            other => other.clone(),
        }
    }
    apart(e, &mut 0)
}

/// `e` with each `all x: T { p }` read only at the values of `T` that
/// `values` hold, at any depth, and a text none of them is: what one
/// measured row can say of a claim over every value (the user's
/// quantifier, read by a test's row). Each drawn value is put in `values`
/// under a name of its own. True when none breaks `p`: the row agrees
/// at what it drew, not for every value. `None` when it draws nothing.
pub(crate) fn drawn_at_row(e: &Expression<Op>, values: &mut BTreeMap<String, Value>, exact: &Exact, most: usize) -> Option<Expression<Op>> {
    let Expression::Apply(op, args) = e else { return Some(e.clone()) };
    let mut inner = Vec::new();
    for a in args {
        inner.push(Arg { binds: a.binds.clone(), body: drawn_at_row(&a.body, values, exact, most)? });
    }
    let (Op::Every(types), [arg]) = (op, inner.as_slice()) else {
        return Some(Expression::Apply(op.clone(), inner));
    };
    let held: Vec<Value> = values.values().cloned().collect();
    let mut tuples: Vec<Vec<Value>> = vec![vec![]];
    for t in types {
        let mut list = vec![];
        for v in &held {
            parts_of(v, t, exact, &mut list);
        }
        if matches!(t, Type::Encoded(c) if **c == Type::Char) {
            let mut fresh = "fresh".to_string();
            while list.contains(&Value::Text(fresh.clone())) {
                fresh.push('\'');
            }
            list.push(Value::Text(fresh));
        }
        let mut next = vec![];
        for tuple in &tuples {
            for v in &list {
                if next.len() < most {
                    let mut tuple = tuple.clone();
                    tuple.push(v.clone());
                    next.push(tuple);
                }
            }
        }
        tuples = next;
    }
    if tuples.is_empty() {
        return None;
    }
    let mut whole = Expression::Apply(Op::Truth(true), vec![]);
    for tuple in tuples.into_iter().rev() {
        let mut body = arg.body.clone();
        for (name, v) in arg.binds.iter().zip(tuple).rev() {
            let at = format!("#all{}", values.len());
            values.insert(at.clone(), v);
            body = Expression::Apply(Op::Let, vec![plain(Expression::Name(at)), Arg { binds: vec![name.clone()], body }]);
        }
        whole = Expression::Apply(Op::And, vec![plain(body), plain(whole)]);
    }
    Some(whole)
}

/// How many nodes `e` has.
fn size(e: &Expression<Op>) -> usize {
    match e {
        Expression::Apply(_, args) => 1 + args.iter().map(|a| size(&a.body)).sum::<usize>(),
        _ => 1,
    }
}

/// How many times the name `x` is read in `e` (names made apart are
/// never bound again inside).
fn reads(e: &Expression<Op>, x: &str) -> usize {
    match e {
        Expression::Name(n) => usize::from(n == x),
        Expression::Apply(_, args) => args.iter().map(|a| reads(&a.body, x)).sum(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TREE: &str = "subject enum Tree { Leaf, Node(Tree, integer, Tree) } subject a { fn f(xs: [integer], t: Tree) -> n: integer { 0 } }";

    /// The values tried of what `TREE`'s function takes, the sequences then
    /// the trees, and the numbers tried of an integer, under `settings`.
    fn tried(settings: Settings, numbers: &[i64]) -> (Vec<Value>, Vec<Value>, Vec<Value>) {
        let model = crate::parse::parse(TREE).unwrap();
        let index = Index::of(&model);
        let reading = Reading::new(&index, Arc::new(calls(&model).unwrap()), settings);
        let constants = Constants { numbers: numbers.iter().map(|n| Rational::new(*n, 1).unwrap()).collect(), texts: vec![], chars: vec![] };
        let of = |t: &Type| reading.values_of(t, &constants);
        let takes = &index.functions["a::f"].takes;
        (of(&takes[0].1), of(&takes[1].1), of(&Type::Int))
    }

    /// The claims of `sequences` in src/agree.mitra, at each longest length,
    /// with more numbers or fewer to try, and few points or many.
    #[test]
    fn sequences_are_tried_from_empty_to_the_longest() {
        let (mut cut, mut whole) = (0, 0);
        for numbers in [vec![], vec![7], vec![7, 100, -30]] {
            for (length, points) in (0..=5).flat_map(|l| [1, 10, 64, 1000].map(|p| (l, p))) {
                let (tried, _, each) = tried(Settings { length, points, ..Settings::default() }, &numbers);
                let tried: Vec<Vec<Value>> = tried.into_iter().map(|v| if let Value::Seq(_, xs) = v { xs } else { panic!("{v:?}") }).collect();
                let long = |n: usize| tried.iter().any(|xs| xs.len() == n);
                // sequences::no_more, from_empty, no_longer, each_length
                assert!(tried.len() <= points && long(0));
                assert!(tried.iter().all(|xs| xs.len() <= length && (xs.is_empty() || long(xs.len() - 1))));
                // The shortest first.
                assert!(tried.windows(2).all(|two| two[0].len() <= two[1].len()));
                // sequences::of_these
                assert!(tried.iter().flatten().all(|x| each.contains(x)));
                if tried.len() == points {
                    cut += 1;
                    continue;
                }
                whole += 1;
                // sequences::as_long, each_alone
                assert!(long(length));
                assert!(length == 0 || each.iter().all(|x| tried.contains(&vec![x.clone()])));
                assert!(points < 64 || numbers.iter().all(|n| each.contains(&Value::Int((*n).into()))), "{each:?}");
            }
        }
        assert!(cut > 5 && whole > 5, "{cut} {whole}");
    }

    /// The claims of `trees` in src/agree.mitra, at each tallest height, and
    /// few points or many.
    #[test]
    fn trees_are_tried_from_a_leaf_to_the_tallest() {
        fn levels(t: &Value, numbers: &mut Vec<Value>) -> usize {
            let Value::Variant(_, i, held) = t else { panic!("{t:?}") };
            match (i, held.as_slice()) {
                (0, []) => 0,
                (1, [l, n, r]) => {
                    numbers.push(n.clone());
                    1 + levels(l, numbers).max(levels(r, numbers))
                }
                other => panic!("{other:?}"),
            }
        }
        let (mut cut, mut whole) = (0, 0);
        for numbers in [vec![], vec![7, 100]] {
            for (height, points) in (0..=4).flat_map(|h| [1, 3, 10, 64, 1000].map(|p| (h, p))) {
                let (_, tried, each) = tried(Settings { height, points, ..Settings::default() }, &numbers);
                let mut held = vec![];
                let tall: BTreeSet<usize> = tried.iter().map(|t| levels(t, &mut held)).collect();
                // trees::few, from_leaf, no_taller, each_height
                assert!(tried.len() <= points && tall.contains(&0));
                assert!(tall.iter().all(|n| *n <= height && (*n == 0 || tall.contains(&(n - 1)))), "{tall:?}, {height} {points}");
                // trees::of_these
                assert!(held.iter().all(|n| each.contains(n)));
                // trees::as_tall
                assert!(tried.len() == points || tall.contains(&height), "{tall:?}, {height} {points}");
                match tried.len() == points {
                    true => cut += 1,
                    false => whole += 1,
                }
            }
        }
        assert!(cut > 3 && whole > 3, "{cut} {whole}");
    }
}
