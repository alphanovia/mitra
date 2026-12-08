//! The model column of explain (the user's rules, 2026-12-05): what
//! Mitra's own runs on the model say of each statement, kept apart from
//! what the system was measured to do.
//!
//! A run on the model raises confidence in the model only. So `check`
//! (agree), `mc` and the reviews of the model give each claim, rule and
//! ensure a verdict of its own: proved, true on the paths read,
//! contradicted, reviewed, or unknown. None of it moves the system's
//! verdict, with one exception, case by case: a claim the model proves
//! on every case of its function's own `if`s and `match`es lends itself
//! to the system once a measured run of the system, agreeing with the
//! model, took each of those cases. What is lent is taken by
//! `assumed:path`: that the code takes the decisions the model does is
//! itself assumed, until a review of the tie says so.
//!
//! What the model computes also says which tests to run on the system:
//! each case no measured run took, each counterexample (a regression
//! test once the model is fixed), each promise `search` finds needed
//! and missing, and each invariant (a property to test over many
//! inputs). Those are asks, X017 to X020.

use crate::agree::{self, Agreement};
use crate::catalogue::{Ask, Code, X017, X018, X019, X020};
use crate::evidence::Ledger;
use crate::model::{Index, Item, Model, Path};
use crate::search::{self, Verdict};
use std::collections::{BTreeMap, BTreeSet};

/// What the model's runs say of one statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    /// On every value and every path: by bounds, by every point, or by
    /// every path `mc` reads with no budget cut and no sample.
    Proved,
    /// True on every path read, but not all were: why.
    Read { paths: usize, why: String },
    /// False in the model: where, as a row when there is one.
    Contradicted { why: String },
    /// No run decides it, and a person who read it agrees.
    Reviewed,
    /// No run decides it: why.
    Unknown { why: String },
}

/// The cases of a claim of a function: the ways through its own `if`s
/// and `match`es the model's run took, and how many of them a measured
/// run of the system took too, agreeing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cases {
    pub read: usize,
    pub measured: usize,
    /// The reading of the function's cases was not cut by the budget.
    pub whole: bool,
    /// Some path took a sample number, text or length: a case other
    /// values would take may not be read.
    pub sampled: bool,
}

/// One statement of the model column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// The claim, rule or ensure.
    pub at: Path,
    pub said: Said,
    /// What said it: `check`, `mc`, `mc over 3 steps`, `from a, b`, a
    /// review's voice.
    pub by: Vec<String>,
    pub cases: Option<Cases>,
    /// Lent to the system: every case of it measured, agreeing.
    pub lent: bool,
}

/// What the model column gives explain.
#[derive(Clone, Debug, Default)]
pub struct Side {
    pub columns: Vec<Column>,
    /// The tests the model says to write or run on the system, all of
    /// them: `mitra asks` lists each.
    pub asks: Vec<Ask>,
    /// How many of them explain shows (`[explain] asks`); the others it
    /// counts.
    pub shown: usize,
}

/// The model column: the runs of `check` and `mc` over the model, the
/// reviews of the model (`reviews`, places in the ledger), and the cases
/// the system was measured on (`ways`: function, way, agreeing).
pub(crate) fn side(
    model: &Model,
    index: &Index,
    ledger: &Ledger,
    reviews: &[usize],
    ways: &[(String, Vec<u32>, bool)],
    settings: &crate::explain::Settings,
) -> Side {
    let symbolic = &settings.agree.symbolic;
    let (agreed, _) = agree::agree(model, &settings.agree);
    let report = search::mc(model, symbolic, None);
    let mut said: BTreeMap<Path, (Said, Vec<String>)> = BTreeMap::new();
    let mut put = |at: Path, s: Said, by: String| {
        let entry = said.entry(at).or_insert((Said::Unknown { why: String::new() }, vec![]));
        if !entry.1.contains(&by) {
            entry.1.push(by);
        }
        entry.0 = stronger(&entry.0, &s);
    };
    // Check: each claim of a function, of a part, over steps.
    for a in &agreed {
        let Some(name) = claim_named(&a.against) else { continue };
        let at = a.at.then(&name);
        let steps = a.against.contains(" over ");
        let by = match steps {
            true => format!("check over {} steps", symbolic.steps),
            false => "check".to_string(),
        };
        let s = match &a.agreement {
            Agreement::Holds => Said::Proved,
            Agreement::Fails { at: point, gives, fault } => Said::Contradicted {
                why: format!(
                    "false at {}{}",
                    point_text(point),
                    match (gives, fault) {
                        (Some(v), _) => format!(", where it gives {}", crate::print::value(v)),
                        (None, Some(f)) => format!(", where it gives no value: {f}"),
                        _ => String::new(),
                    }
                ),
            },
            Agreement::Wrong { why, .. } => Said::Contradicted { why: why.clone() },
            Agreement::Unknown { why } => Said::Unknown { why: why.clone() },
            Agreement::Endless { .. } => Said::Unknown { why: "a loop never ends at some point".to_string() },
            Agreement::Uncalled { .. } => continue,
        };
        put(at, s, by);
    }
    // Tests of evaluations: true only where true at every entry, so the
    // weakest of its runs (the user's form, 2026-12-08).
    let mut tests: BTreeMap<Path, Said> = BTreeMap::new();
    for a in agreed.iter().filter(|a| matches!(index.items.get(&a.at), Some(Item::Test))) {
        let s = match &a.agreement {
            Agreement::Holds => Said::Proved,
            Agreement::Wrong { why, .. } => Said::Contradicted { why: format!("{}: {why}", a.against) },
            Agreement::Unknown { why } => Said::Unknown { why: format!("{}: {why}", a.against) },
            Agreement::Endless { .. } => Said::Unknown { why: format!("{}: a loop never ends", a.against) },
            Agreement::Fails { .. } | Agreement::Uncalled { .. } => Said::Unknown { why: a.against.clone() },
        };
        let was = tests.remove(&a.at);
        tests.insert(a.at.clone(), match was {
            Some(w) => weaker(&w, &s),
            None => s,
        });
    }
    for (at, s) in tests {
        put(at, s, "check".to_string());
    }
    // mc: each claim of a function with a body, its inputs free.
    for o in &report.outcomes {
        let at = o.at.then(&o.claim);
        let row = report
            .findings
            .iter()
            .find(|f| f.at == o.at && f.message.starts_with(&format!("claim `{}`", o.claim)))
            .map(|f| f.message.clone());
        let s = match &o.verdict {
            Verdict::Holds => Said::Proved,
            Verdict::HoldsOnRead { paths, why } => Said::Read { paths: *paths, why: why.clone() },
            Verdict::Fails => Said::Contradicted { why: row.unwrap_or_else(|| "false on a path".to_string()) },
            Verdict::Unknown { why } => Said::Unknown { why: why.clone() },
        };
        put(at, s, "mc".to_string());
    }
    // Rules: a proof check shows.
    for (at, item) in &index.items {
        if let Item::Rule(rule) = item {
            let s = match index.shows(at, rule) {
                Some(true) => Said::Proved,
                Some(false) => Said::Unknown { why: "its proof does not give it".to_string() },
                None => Said::Unknown { why: "it has no proof check reads".to_string() },
            };
            put(at.clone(), s, "check".to_string());
        }
    }
    // Reviews of the model (letter I): a person read it.
    for &i in reviews {
        let Some(r) = ledger.reviews.get(i) else { continue };
        let s = match r.holds {
            true => Said::Reviewed,
            false => Said::Contradicted { why: format!("{} says it does not hold", r.by) },
        };
        put(r.prop.clone(), s, format!("review by {}", r.by));
    }
    // Ensures: through what they are from, as the link is written.
    let mut done: BTreeMap<Path, Said> = said.iter().map(|(k, (s, _))| (k.clone(), s.clone())).collect();
    for (at, item) in &index.items {
        if let Item::Ensure(e) = item {
            if e.from.is_empty() {
                continue;
            }
            let s = through(index, at, &mut done, &mut BTreeSet::new());
            let names: Vec<String> = e.from.iter().map(|l| l.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(", ")).collect();
            let entry = said.entry(at.clone()).or_insert((Said::Unknown { why: String::new() }, vec![]));
            entry.1.push(format!("from {}", names.join(" or ")));
            entry.0 = stronger(&entry.0, &s);
        }
    }
    // Cases (the user's D): each function's ways the model read, and
    // those a measured run of the system took, agreeing.
    let mut cases: BTreeMap<Path, Vec<&search::Case>> = BTreeMap::new();
    for c in &report.cases {
        cases.entry(c.at.clone()).or_default().push(c);
    }
    let agreeing: BTreeSet<(String, Vec<u32>)> = ways
        .iter()
        .filter(|(_, _, ok)| *ok)
        .map(|(f, w, _)| (f.clone(), w.clone()))
        .collect();
    let mut columns = Vec::new();
    for (at, (s, by)) in said {
        let function = at.names.len() >= 3 && matches!(index.items.get(&at), Some(Item::Claim));
        let owner = Path { names: at.names[..at.names.len().saturating_sub(1)].to_vec() };
        let counted = cases.get(&owner).filter(|_| function).map(|read| {
            let measured = read
                .iter()
                .filter(|c| agreeing.contains(&(owner.to_string(), c.way.clone())))
                .count();
            Cases {
                read: read.len(),
                measured,
                whole: report.whole.get(&owner).is_some_and(|w| w.0),
                sampled: report.whole.get(&owner).is_some_and(|w| w.1),
            }
        });
        let lent = s == Said::Proved
            && counted.as_ref().is_some_and(|c| c.whole && c.read > 0 && c.measured == c.read);
        columns.push(Column { at, said: s, by, cases: counted, lent });
    }
    let asks = asks(model, index, &columns, &cases, &agreeing, symbolic);
    Side {
        columns,
        asks,
        shown: settings.asks,
    }
}

/// The tests the model says to write: unmeasured cases first (X017),
/// then counterexamples (X018), promises search finds needed (X019),
/// and invariants (X020).
fn asks(
    model: &Model,
    index: &Index,
    columns: &[Column],
    cases: &BTreeMap<Path, Vec<&search::Case>>,
    agreeing: &BTreeSet<(String, Vec<u32>)>,
    symbolic: &search::Settings,
) -> Vec<Ask> {
    let ask = |code: Code, at: &Path, message: String, line: String| Ask {
        code,
        at: at.clone(),
        from: None,
        message,
        line,
        blocking: false,
    };
    let mut out = Vec::new();
    // A case of a function whose claims the model holds, no measured run
    // took: the claims lend nothing there.
    for (f, read) in cases {
        let held: Vec<&Column> = columns
            .iter()
            .filter(|c| c.cases.is_some() && c.at.names.len() == f.names.len() + 1 && c.at.names.starts_with(&f.names))
            .filter(|c| matches!(c.said, Said::Proved | Said::Read { .. }))
            .collect();
        if held.is_empty() {
            continue;
        }
        let names: Vec<String> = held.iter().map(|c| format!("`{}`", c.at.names.last().cloned().unwrap_or_default())).collect();
        for (k, c) in read.iter().enumerate() {
            if agreeing.contains(&(f.to_string(), c.way.clone())) {
                continue;
            }
            out.push(ask(
                X017,
                f,
                format!(
                    "case {} of {} of `{f}`: the model holds its claims {} there, and no measured run of the system took it, so nothing lends to the system there",
                    k + 1,
                    read.len(),
                    names.join(", ")
                ),
                c.row.clone(),
            ));
        }
    }
    // A counterexample: fix the model, then keep the row as a test.
    for c in columns {
        if let Said::Contradicted { why } = &c.said {
            if c.by.iter().any(|b| b.starts_with("check") || b == "mc") {
                // A test of an evaluation whose entries the system gave:
                // what failed is the system's run, judged by the model.
                let measured = c.at.names.len() == 2
                    && model.parts.iter().any(|p| {
                        p.name == c.at.names[0]
                            && p.kind == crate::model::Kind::Evaluation
                            && matches!(p.entries, crate::model::Entries::Measured { .. } | crate::model::Entries::Reader { .. })
                    });
                let message = match measured {
                    true => format!("the system fails `{}` on entries it gave: fix the system, or the evaluation if it asks the wrong thing, then run it again", c.at),
                    false => format!("the model breaks `{}`: fix the model, then keep the case as a test of the system", c.at),
                };
                out.push(ask(
                    X018,
                    &c.at,
                    message,
                    // The row alone, when the reading wrote one.
                    why.split_once("the first: ").map_or(why.clone(), |(_, row)| row.to_string()),
                ));
            }
        }
    }
    // A promise the model needs and no function with no body makes.
    for f in search::search(model, symbolic, true).findings {
        out.push(ask(
            X019,
            &f.at,
            format!("{}: claim it in the model, and test that the real function gives it", f.message),
            f.message.clone(),
        ));
    }
    // An invariant: a property to test over many inputs of the code.
    for c in columns {
        let invariant = c.by.iter().any(|b| b.contains(" over "))
            || claim_of(model, &c.at).is_some_and(|cl| cl.invariant.is_some());
        if invariant && matches!(c.said, Said::Proved | Said::Read { .. }) {
            let _ = index;
            out.push(ask(
                X020,
                &c.at,
                format!("`{}` holds in the model at every step or turn: test it of the code over many inputs", c.at),
                format!("a property test of `{}`", c.at),
            ));
        }
    }
    out
}

/// The claim at `at`, a function's.
fn claim_of<'m>(model: &'m Model, at: &Path) -> Option<&'m crate::model::Claim> {
    let [part, f, c] = at.names.as_slice() else { return None };
    model
        .parts
        .iter()
        .filter(|p| &p.name == part)
        .flat_map(|p| &p.functions)
        .find(|g| &g.name == f)?
        .claims
        .iter()
        .find(|cl| &cl.name == c)
}

/// What an ensure says through what it is from, as the link is written:
/// proved when every piece of one list is, contradicted when every list
/// holds a piece the model breaks.
fn through(
    index: &Index,
    at: &Path,
    done: &mut BTreeMap<Path, Said>,
    on: &mut BTreeSet<Path>,
) -> Said {
    if let Some(s) = done.get(at).filter(|s| !matches!(s, Said::Unknown { .. })) {
        return s.clone();
    }
    let Some(Item::Ensure(e)) = index.items.get(at) else {
        return match done.get(at) {
            Some(Said::Unknown { why }) if why.is_empty() => Said::Unknown { why: format!("`{at}` is not decided by a run of the model") },
            Some(s) => s.clone(),
            None => Said::Unknown { why: format!("`{at}` is not read by a run of the model: a promise of a function with no body, or said in words") },
        };
    };
    if e.from.is_empty() || !on.insert(at.clone()) {
        return Said::Unknown { why: format!("`{at}` is said in words only, or is from itself") };
    }
    let mut best = Said::Unknown { why: String::new() };
    let mut broken = 0;
    for list in &e.from {
        let read: Vec<Said> = list.iter().map(|p| through(index, p, done, on)).collect();
        if let Some(c) = read.iter().find(|s| matches!(s, Said::Contradicted { .. })) {
            broken += 1;
            best = match best {
                Said::Unknown { .. } => c.clone(),
                b => b,
            };
            continue;
        }
        let weakest = read.iter().fold(Said::Proved, |w, s| weaker(&w, s));
        best = stronger(&best, &weakest);
    }
    if broken > 0 && broken < e.from.len() && matches!(best, Said::Contradicted { .. }) {
        best = Said::Unknown { why: format!("one way `{at}` is from is broken in the model") };
    }
    if let Said::Unknown { why } = &mut best {
        if why.is_empty() {
            *why = format!("nothing `{at}` is from is shown in the model");
        }
    }
    on.remove(at);
    done.insert(at.clone(), best.clone());
    best
}

/// How strong a verdict is, for one statement read several ways: a
/// contradiction first, then a proof, a reading, a review.
fn rank(s: &Said) -> u8 {
    match s {
        Said::Contradicted { .. } => 4,
        Said::Proved => 3,
        Said::Read { .. } => 2,
        Said::Reviewed => 1,
        Said::Unknown { .. } => 0,
    }
}

fn stronger(a: &Said, b: &Said) -> Said {
    match (a, b) {
        (Said::Unknown { why }, Said::Unknown { .. }) if why.is_empty() => b.clone(),
        // Of two contradictions, the one written as a row.
        (Said::Contradicted { why: x }, Said::Contradicted { why: y }) if !x.contains("when ") && y.contains("when ") => b.clone(),
        _ if rank(b) > rank(a) => b.clone(),
        _ => a.clone(),
    }
}

/// The weaker of two, for what rests on both: a contradiction aside.
fn weaker(a: &Said, b: &Said) -> Said {
    let r = |s: &Said| match s {
        Said::Proved => 3,
        Said::Read { .. } => 2,
        Said::Reviewed => 1,
        _ => 0,
    };
    match r(b) < r(a) {
        true => b.clone(),
        false => a.clone(),
    }
}

/// `claim `c`` or `claim `c` over 3 steps`: `c`. Not a record's claim of
/// what a function gives.
fn claim_named(against: &str) -> Option<String> {
    let rest = against.strip_prefix("claim `")?;
    let (name, after) = rest.split_once('`')?;
    if after.contains("of what") || name.contains("::") {
        return None;
    }
    Some(name.to_string())
}

fn point_text(at: &[(String, crate::simulation::Value)]) -> String {
    let shown: Vec<String> = at.iter().map(|(n, v)| format!("{n} = {}", crate::print::value(v))).collect();
    match shown.is_empty() {
        true => "()".to_string(),
        false => shown.join(", "),
    }
}
