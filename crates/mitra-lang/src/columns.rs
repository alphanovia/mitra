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
//! itself assumed, until a review of the tie says so: explained then.
//!
//! So a proof counts here on its own, with no review of a tie and no
//! run of the system (the user's go on finding 45 Y5, 2026-12-23). A test
//! a promise also rests on never hides it: one `check` plays and finds
//! true is one scenario, no more, and one only the system can run says
//! nothing of the model.
//!
//! What the model computes also says which tests to run on the system:
//! each case no measured run took, each counterexample (a regression
//! test once the model is fixed), each promise `search` finds needed
//! and missing, and each invariant (a property to test over many
//! inputs). Those are asks, X017 to X020.

use crate::agree::{self, Agreement};
use crate::catalogue::{Ask, Code, A029, X017, X018, X019, X020, X022};
use crate::evidence::Ledger;
use crate::judgement::Prop;
use crate::model::{Index, Item, Model, Path, World};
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
    /// Of a function Mitra compiled, with all it reaches: the proof is of
    /// the code too, with no case to measure.
    pub compiled: bool,
    /// When lent, a run that took each case, as explain names it.
    pub runs: Vec<Prop>,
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

/// A case of a function a measured run of the system took.
#[derive(Clone, Debug)]
pub(crate) struct Way {
    pub function: String,
    pub way: Vec<u32>,
    /// Whether the system did there what the model does.
    pub agrees: bool,
    /// What the run gave, as the measurement's voice takes it.
    pub ran: Prop,
}

/// The model column: the runs of `check` and `mc` over the model, the
/// reviews of the model (`reviews`, places in the ledger), and the cases
/// the system was measured on (`ways`); the functions compiled whole.
pub(crate) fn side(
    model: &Model,
    index: &Index,
    ledger: &Ledger,
    reviews: &[usize],
    ways: &[Way],
    whole: &BTreeMap<String, crate::explain::Through>,
    settings: &crate::explain::Settings,
) -> Side {
    let symbolic = &settings.agree.symbolic;
    let (agreed, found) = agree::agree(model, &settings.agree);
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
            Agreement::Unknown { why } | Agreement::Open { why } => Said::Unknown { why: why.clone() },
            Agreement::Endless { .. } => Said::Unknown { why: "a loop never ends at some point".to_string() },
            Agreement::Uncalled { .. } => continue,
        };
        put(at, s, by);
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
    let known = Known {
        index,
        tests: tests(model, index, &agreed),
        said: said.iter().map(|(k, (s, _))| (k.clone(), s.clone())).collect(),
    };
    let mut done = BTreeMap::new();
    for (at, item) in &index.items {
        if let Item::Ensure(e) = item {
            if e.from.is_empty() {
                continue;
            }
            let s = known.through(at, &mut done, &mut BTreeSet::new());
            let names: Vec<String> = e.from.iter().map(|l| l.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(", ")).collect();
            let entry = said.entry(at.clone()).or_insert((Said::Unknown { why: String::new() }, vec![]));
            entry.1.push(format!("from {}", names.join(" or ")));
            let left: BTreeSet<String> =
                e.from.iter().flatten().filter(|p| known.tests.get(p) == Some(&Played::System)).map(|p| p.to_string()).collect();
            if !left.is_empty() {
                entry.1.push(format!("left to the system: {}", left.into_iter().collect::<Vec<_>>().join(", ")));
            }
            entry.0 = stronger(&entry.0, &s);
        }
    }
    // Cases (the user's D): each function's ways the model read, and
    // those a measured run of the system took, agreeing.
    let mut cases: BTreeMap<Path, Vec<&search::Case>> = BTreeMap::new();
    for c in &report.cases {
        cases.entry(c.at.clone()).or_default().push(c);
    }
    // A case one run took and another disagreed on is not agreed.
    let mut agreeing: BTreeMap<(String, Vec<u32>), Prop> = BTreeMap::new();
    for w in ways.iter().filter(|w| w.agrees) {
        agreeing.entry((w.function.clone(), w.way.clone())).or_insert_with(|| w.ran.clone());
    }
    for w in ways.iter().filter(|w| !w.agrees) {
        agreeing.remove(&(w.function.clone(), w.way.clone()));
    }
    let mut columns = Vec::new();
    for (at, (s, by)) in said {
        let function = at.names.len() >= 3 && matches!(index.items.get(&at), Some(Item::Claim));
        let owner = Path { names: at.names[..at.names.len().saturating_sub(1)].to_vec() };
        let counted = cases.get(&owner).filter(|_| function).map(|read| {
            let measured = read
                .iter()
                .filter(|c| agreeing.contains_key(&(owner.to_string(), c.way.clone())))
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
        let runs = cases
            .get(&owner)
            .into_iter()
            .flatten()
            .filter(|_| lent)
            .filter_map(|c| agreeing.get(&(owner.to_string(), c.way.clone())).cloned())
            .collect();
        let compiled = function && s == Said::Proved && whole.contains_key(&owner.to_string());
        columns.push(Column { at, said: s, by, cases: counted, lent, compiled, runs });
    }
    let mut asks = asks(model, index, &columns, &cases, &agreeing, symbolic);
    // An `as` no bound shows fits (A029): bound what it reads, or test
    // the code past the range (the user's go on `as`, 2026-12-19).
    for f in found.iter().filter(|f| f.code == A029) {
        let cast = f.message.split('`').nth(1).unwrap_or_default().to_string();
        asks.push(Ask {
            code: X022,
            at: f.at.clone(),
            from: None,
            message: format!("{}: bound what it reads in the model so check shows it fits, or test the code where it does not", f.message.split(": a run past").next().unwrap_or(&f.message)),
            line: format!("`{}` where `{cast}` does not fit", f.at),
            blocking: false,
        });
    }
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
    agreeing: &BTreeMap<(String, Vec<u32>), Prop>,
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
            .filter(|c| matches!(c.said, Said::Proved | Said::Read { .. }) && !c.compiled)
            .collect();
        if held.is_empty() {
            continue;
        }
        let names: Vec<String> = held.iter().map(|c| format!("`{}`", c.at.names.last().cloned().unwrap_or_default())).collect();
        for (k, c) in read.iter().enumerate() {
            if agreeing.contains_key(&(f.to_string(), c.way.clone())) {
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
                out.push(ask(
                    X018,
                    &c.at,
                    format!("the model breaks `{}`: fix the model, then keep the case as a test of the system", c.at),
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

/// What `check` finds of a test of an `evals` block, played on the model.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Played {
    /// Every row of it true in the model: how many.
    True(usize),
    /// A row false in the model: which, and why.
    False(String),
    /// Not decided: why.
    Unknown(String),
    /// Only the system can run it: it plays a live world, or calls a
    /// function with no body the model does not settle.
    System,
}

/// Each test of the model, as `check` played it.
fn tests(model: &Model, index: &Index, agreed: &[agree::Agreed]) -> BTreeMap<Path, Played> {
    let mut out = BTreeMap::new();
    for at in index.items.iter().filter(|(_, i)| matches!(i, Item::Test)).map(|(at, _)| at) {
        let rows: Vec<&agree::Agreed> = agreed.iter().filter(|a| &a.at == at).collect();
        let owner = at.names[..at.names.len().saturating_sub(1)].join("::");
        let live = model
            .parts
            .iter()
            .filter(|p| p.name == owner)
            .flat_map(|p| &p.worlds)
            .any(|(t, _, w)| at.names.last() == Some(t) && *w == World::Live);
        let wrong = rows.iter().find_map(|a| match &a.agreement {
            Agreement::Fails { at: point, .. } => Some(format!("{} is false at {}", a.against, point_text(point))),
            Agreement::Wrong { why, .. } => Some(format!("{} {why}", a.against)),
            Agreement::Uncalled { call, .. } => Some(format!("{}: the run never makes `{call}`", a.against)),
            _ => None,
        });
        let open = rows.iter().find_map(|a| match &a.agreement {
            Agreement::Unknown { why } => Some(why.clone()),
            Agreement::Endless { .. } => Some("a loop never ends in it".to_string()),
            _ => None,
        });
        let count = index.functions.get(&at.to_string()).map_or(0, |f| f.facts.len());
        let played = match (wrong, open) {
            (Some(why), _) => Played::False(why),
            _ if live || rows.iter().any(|a| matches!(a.agreement, Agreement::Open { .. })) => Played::System,
            (_, Some(why)) => Played::Unknown(why),
            _ if rows.is_empty() => Played::Unknown("check played no row of it".to_string()),
            _ => Played::True(count),
        };
        out.insert(at.clone(), played);
    }
    out
}

/// What the ensures are read from.
struct Known<'a, 'm> {
    index: &'a Index<'m>,
    tests: BTreeMap<Path, Played>,
    /// What the runs and the reviews say of each statement itself.
    said: BTreeMap<Path, Said>,
}

impl Known<'_, '_> {
    /// What one list of an ensure says: the weakest of its claims, rules,
    /// requires and ensures. A test found true adds nothing to them and
    /// takes nothing away, and one left to the system says nothing of the
    /// model. A list of tests alone is true on their rows, never proved.
    fn listed(&self, list: &[Path], done: &mut BTreeMap<Path, Said>, on: &mut BTreeSet<Path>) -> Said {
        let mut weakest: Option<Said> = None;
        let mut rows = 0;
        for p in list {
            let said = match self.tests.get(p) {
                Some(Played::True(n)) => {
                    rows += n;
                    continue;
                }
                Some(Played::System) => continue,
                Some(Played::False(why)) => Said::Contradicted { why: format!("the test `{p}` fails in the model: {why}") },
                Some(Played::Unknown(why)) => Said::Unknown { why: format!("the test `{p}`: {why}") },
                None => self.through(p, done, on),
            };
            if matches!(said, Said::Contradicted { .. }) {
                return said;
            }
            weakest = Some(match weakest {
                Some(w) => weaker(&w, &said),
                None => said,
            });
        }
        match weakest {
            Some(said) => said,
            None if rows > 0 => Said::Read { paths: rows, why: "it rests on tests alone, each row one scenario".to_string() },
            None => Said::Unknown { why: "it rests on tests only the system can run".to_string() },
        }
    }

    /// What a statement says; an ensure, through what it is from, as the
    /// link is written: proved when every piece of one list is,
    /// contradicted when every list holds a piece the model breaks. What
    /// a review says of the ensure itself never hides a proof of it.
    fn through(&self, at: &Path, done: &mut BTreeMap<Path, Said>, on: &mut BTreeSet<Path>) -> Said {
        if let Some(s) = done.get(at) {
            return s.clone();
        }
        let itself = self.said.get(at);
        let e = match self.index.items.get(at) {
            Some(Item::Ensure(e)) => e,
            // A require that names an ensure is that ensure.
            Some(Item::Require(r)) if itself.is_none_or(|s| matches!(s, Said::Unknown { .. })) => match &r.from {
                crate::model::Source::Ensure(named) => return self.through(named, done, on),
                crate::model::Source::Prose(_) => return Said::Unknown { why: format!("`{at}` is said in words only: the world must give it") },
            },
            _ => {
                return match itself {
                    Some(Said::Unknown { why }) if why.is_empty() => Said::Unknown { why: format!("`{at}` is not decided by a run of the model") },
                    Some(s) => s.clone(),
                    None => Said::Unknown { why: format!("`{at}` is not read by a run of the model: a promise of a function with no body, or said in words") },
                }
            }
        };
        if e.from.is_empty() || !on.insert(at.clone()) {
            return itself
                .cloned()
                .unwrap_or_else(|| Said::Unknown { why: format!("`{at}` is said in words only, or is from itself") });
        }
        let mut best = Said::Unknown { why: String::new() };
        let mut broken = 0;
        for list in &e.from {
            let said = self.listed(list, done, on);
            if matches!(said, Said::Contradicted { .. }) {
                broken += 1;
                best = match best {
                    Said::Unknown { .. } => said,
                    b => b,
                };
                continue;
            }
            best = stronger(&best, &said);
        }
        if broken > 0 && broken < e.from.len() && matches!(best, Said::Contradicted { .. }) {
            best = Said::Unknown { why: format!("one way `{at}` is from is broken in the model") };
        }
        if let Said::Unknown { why } = &mut best {
            if why.is_empty() {
                *why = format!("nothing `{at}` is from is shown in the model");
            }
        }
        if let Some(s) = itself {
            best = stronger(&best, s);
        }
        on.remove(at);
        done.insert(at.clone(), best.clone());
        best
    }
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
