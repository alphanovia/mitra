//! Explain (`docs/design/explain.md`): does the model explain the system,
//! assuming the evidence, and if not, where? The second question.
//!
//! Explain reads a model `check` accepts and a ledger. It writes what
//! each holds as takings: each leaf of the model is taken true once by
//! the voice `model`, with no weight (count 0): what the model alone says,
//! and every one of them can be blamed. A rule a proof shows is taken by
//! the checker instead. A review takes its proposition, or each tie of
//! the item it names. A measurement takes, at the point it measured,
//! that the function is correct there, and that each of its claims
//! holds there, when the model says what to expect: its body or an
//! row gives a value, or its claims decide. Each of those it links
//! to the model by a rule it writes, which the checker takes: what the
//! run gave there (taken by the test) and the ties of what the
//! measurement went through, with a claim for a claim's instance, give
//! it.
//!
//! Then judgement applies every rule it can, forward (ponens) and back
//! (tollens), and alls and anys by their points, until nothing changes.
//! Each proposition is explained when some set of takings it follows
//! from holds none of the model's own, contradicted when it follows
//! false from some, and unsupported otherwise.
//!
//! A review of a promise is a piece of it like those its `from` lists,
//! and can be wrong (the user's rule, 2026-12-23): with it the promise
//! stands only as far as those pieces do. A piece found false makes the
//! promise false, once every list has one, and the review with it. That
//! goes up only: what a promise found false says of its pieces, by its
//! link, is not carried up again. Nothing given is dropped
//! quietly: what explain cannot read is a finding (suit `X`).

use crate::catalogue::{
    Ask, Finding, Hint, X001, X002, X003, X004, X005, X006, X007, X008, X009, X010, X011, X012, X024,
    X013, X014, X015, X016, X021, X023,
};
use crate::evidence::{self, port, Ledger, Measurement};
use crate::expression::{eval, Arg, Expression, Fault};
use crate::judgement::{self, Definition, Judgement, Opinion, Point, Prop, Rests, Taking, Term};
use crate::model::{self, Function, Index, Item, Kind, Model, Path};
use crate::print;
use crate::simulation::{call_at, matches, Calls, Exact, Op, Undefined, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The voice of what only the model says: each of its leaves, taken
/// true once, with no weight.
pub const MODEL: &str = "model";
/// The voice of what Mitra checked: a rule a proof shows, and each rule
/// explain writes to link a measurement to the model.
pub const CHECK: &str = "machine:mitra-check";
/// The voice of a link no one reviewed: an ensure's `from` list, taken
/// as written. It is our own reasoning, so it is no evidence: what rests
/// on it is unsupported until a review answers it (the user's choice,
/// 2026-12-24).
pub const LINK: &str = "assumed:link";
/// The voice of a claim of a function a measured run went through, read
/// at the point the model's run called it: the test saw only the caller,
/// so that the code went that way, as the model does, is assumed
/// (finding 14, the user's choice of the reading by the model).
pub const PATH: &str = "assumed:path";
/// The voice of a boundary: what the world is claimed to do, which no
/// one can change, only see again. It starts assumed, with no weight;
/// runs of the world and reviews give it some (the user's foundations,
/// 2026-12-24).
pub const WORLD: &str = "assumed:world";
/// The voice of Verus, which proved a claim on the Rust `mitra generate`
/// wrote: what it was asked is Mitra's own text, so no one reviews it.
pub const VERUS: &str = "machine:verus";
/// The voice of Mitra's compiler, on the code `mitra generate` compiled
/// from a body: that it does what the body does (the user's choice,
/// 2026-12-25). Code anyone else wrote has it on no tie.
pub const COMPILER: &str = "machine:mitra-compile";

/// The voice of a run that judged an ensure (`evidence::Ruling`) and no
/// one reviewed: the ensure is said in words, so nothing checks that the
/// run shows it;
/// that it does is, as a link, our own word (finding 1), until a review
/// of the ensure, seeing the run, answers it.
pub const SHOWS: &str = "assumed:judge";

/// How far explain goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Rounds of judging, at most: each applies every rule once.
    /// Default 64. A finding says when judging stopped there.
    pub rounds: usize,
    /// An all or an any is decided by every one of its points only when
    /// its ranges hold at most this many. Default 1,024.
    pub cases: usize,
    /// A rule is applied only when the sets of takings its premises rest
    /// on, taken together, number at most this many: each way to have
    /// every premise is one more set its conclusion rests on, and
    /// judgement keeps the smallest by comparing each with each. Counted
    /// once only the smallest are kept, not by multiplying the premises'
    /// counts. Default 1,024. A finding names each rule left out.
    pub rests: usize,
    /// How far one computation through calls may go: past it, X009, and
    /// nothing is decided there.
    pub budget: crate::simulation::Budget,
    /// The most points an `all` in a claim is drawn at, read at a row:
    /// agree's `points` (`[agree] points`), default 64.
    pub points: usize,
    /// Whether explain runs `check` and `mc` on the model for the model
    /// column (`[explain] runs`, default true).
    pub runs: bool,
    /// The most tests the model asks for, shown (`[explain] asks`,
    /// default 20); the others are counted.
    pub asks: usize,
    /// How check and mc read the model: `[agree]`, `[symbolic]`.
    pub agree: crate::agree::Settings,
    /// An evals test never run on the system blocks
    /// (`[explain] e2e = "blocking"`), or is advice (the default).
    pub e2e_blocking: bool,
    /// A promise that is not strong blocks (`[explain] strength =
    /// "blocking"`), or is advice (the default): X023.
    pub strength_blocking: bool,
    /// What evidence weighs, and the numbers the words of strength
    /// start at: `[numbers]`.
    pub numbers: crate::numbers::Settings,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            rounds: 64,
            cases: 1024,
            rests: 1024,
            budget: crate::simulation::Budget::default(),
            points: crate::agree::Settings::default().points,
            runs: true,
            asks: 20,
            agree: crate::agree::Settings::default(),
            e2e_blocking: false,
            strength_blocking: false,
            numbers: crate::numbers::Settings::default(),
        }
    }
}

/// What the evidence says of a proposition: logic, on two families of
/// pieces (the user's foundations, 2026-12-24). A boundary speaks of what
/// we can't change, only see again: it is assumed, or contradicted. Any
/// other is ours to show: unsupported, explained, or contradicted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// It follows true from evidence, checks and what is assumed of the
    /// world: explained given those.
    Explained,
    /// A boundary: what the world is claimed to do.
    Assumed,
    /// It follows false from these sets of takings.
    Contradicted { against: Rests },
    /// Only what the model alone says holds it, or nothing does.
    Unsupported,
}

/// The verdict on a proposition, with the path of what it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdicted {
    pub at: Path,
    pub prop: Prop,
    pub verdict: Verdict,
}

/// Where a taking comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    /// A leaf of the model, which only the model says.
    Model,
    /// The measurement of the ledger at this place.
    Measurement(usize),
    /// The review of the ledger at this place.
    Review(usize),
    /// A rule of the model its proof shows.
    Proof,
    /// A rule explain wrote to link a measurement to the model.
    Written,
    /// A link no one reviewed, taken as written (`LINK`).
    Link,
    /// What the world is claimed to do, assumed (`WORLD`).
    World,
    /// A require that names an ensure: that ensure by another name, so
    /// the checker takes the link (`CHECK`).
    Named,
    /// A claim of a function a measured run went through, at the point
    /// the model's run called it (`PATH`), measurement `usize`'s.
    Path(usize),
    /// What a run said of an ensure, ruling `usize` of the ledger: it
    /// passed, or not, by the run's voice.
    Ruling(usize),
    /// A claim a prover showed on the code written, for every input,
    /// ruling `usize` of the ledger.
    Prover(usize),
    /// The tie of code Mitra compiled, `usize` of the ledger's.
    Compiler(usize),
    /// That a run shows the ensure it judged, no one reviewed
    /// (`SHOWS`).
    Shows,
    /// A claim the model proves on every case of its function, each case
    /// taken by a measured run agreeing with the model (`PATH`): lent to
    /// the system (the user's D). A review of the ties lifts it.
    Lent,
}

/// What explain gives.
#[derive(Clone, Debug, Default)]
pub struct Explanation {
    /// Each proposition of the model, then each a measurement wrote:
    /// where a function is correct, where a claim holds.
    pub verdicts: Vec<Verdicted>,
    /// All that judging gave, by proposition: what blame reads.
    pub opinions: BTreeMap<Prop, Opinion>,
    /// Where each taking comes from.
    pub sources: BTreeMap<Taking, Source>,
    /// Measurements that say the same, by the same voice, read as one,
    /// their counts added: by the first one's place, all of theirs.
    pub same: BTreeMap<usize, Vec<usize>>,
    /// Each taking a proof by cases read at a point, with the others that
    /// say the same there: dropping it alone leaves the all to them.
    pub alike: BTreeMap<Taking, Vec<Taking>>,
    pub findings: Vec<Finding>,
    pub hints: Vec<Hint>,
    /// The reviews the model needs and no voice gave: of each link, and
    /// of each ensure said only in words.
    pub asks: Vec<Ask>,
    /// The model column: what Mitra's runs on the model and the reviews
    /// of the model say, apart from the system; the tests it asks for.
    pub model: crate::columns::Side,
    /// The reviews of the model, by place in the ledger: they name no
    /// test and no tie, so they count in the model column only.
    pub model_reviews: Vec<usize>,
    /// Each evals test, and whether
    /// a measured run of the system took it and agreed (the user's A,
    /// 2026-12-06).
    pub e2e: Vec<(Path, bool)>,
    /// The reviews the model needs: those answered, and all of them
    /// (answered and asked, X012).
    pub reviewed: (usize, usize),
    /// What holds each piece of the model: where its number comes from
    /// (`src/trust.rs`).
    pub trust: crate::trust::Trust,
    /// Each piece only unreviewed links keep from being explained, with
    /// those links.
    pub waiting: BTreeMap<Prop, Vec<Prop>>,
    /// How strong each promise that stands is (`src/strength.rs`).
    pub strengths: Vec<crate::strength::Strengthened>,
    /// The promises of the model, but std's: how many.
    pub promises: usize,
    /// Each promise that does not stand: the first of its pieces that does
    /// not either, and whether that one is false.
    pub held_back: BTreeMap<Path, (Path, bool)>,
}

/// Explain the system: the model, assuming the evidence.
pub fn explain(model: &Model, ledger: &Ledger, settings: &Settings) -> Explanation {
    // The store's ties are the model's, with the code's.
    if let Some(tied) = evidence::with_ties(model, ledger) {
        return explain(&tied, ledger, settings);
    }
    let index = Index::of(model);
    let library = model::calls(model)
        .unwrap_or_default()
        .budget(settings.budget);
    let refused: BTreeSet<Path> = evidence::check(model, ledger)
        .into_iter()
        .map(|e| e.at)
        .collect();
    let mut given = Given {
        index: &index,
        model,
        library: &library,
        takings: Vec::new(),
        sources: BTreeMap::new(),
        rules: index.definitions.clone(),
        written: Vec::new(),
        findings: Vec::new(),
        observed: BTreeMap::new(),
        measured: measured_points(&index, ledger),
        points: settings.points,
        agree: &settings.agree,
        open: Vec::new(),
        ways: Vec::new(),
        system: Vec::new(),
        rising: Vec::new(),
        doubting: Vec::new(),
        forward: BTreeSet::new(),
        answered: BTreeSet::new(),
        held: BTreeMap::new(),
        seen_by: BTreeMap::new(),
        compiled: BTreeMap::new(),
    };
    given.pieces();
    // The links a review answers: those are not taken as written.
    let reviewed: BTreeSet<Prop> = ledger
        .reviews
        .iter()
        .enumerate()
        .filter(|(i, _)| !refused.contains(&Path::to(&["reviews", &i.to_string()])))
        .filter_map(|(_, r)| model::link(&index, &r.prop, r.from.as_ref()?))
        .collect();
    // What the model alone says: each leaf, taken true once. A proof the
    // checker shows, and a require naming an ensure, the checker takes;
    // a link no one reviewed, `LINK` takes.
    let world = of_the_world(model, &index);
    for prop in &world {
        given.take(prop.clone(), true, 0, WORLD, Source::World);
    }
    for (at, prop) in model::leaves(model) {
        if world.contains(&prop) {
            continue;
        }
        let links = evidence::links(&index, &at);
        let link = links
            .iter()
            .any(|list| model::link(&index, &at, list).as_ref() == Some(&prop));
        let source = match index.items.get(&at) {
            Some(Item::Rule(rule))
                if prop == Prop::Named(at.to_string()) && index.shows(&at, rule) == Some(true) =>
            {
                Source::Proof
            }
            Some(Item::Require(_)) if link => Source::Named,
            Some(Item::Ensure(_)) if link && reviewed.contains(&prop) => continue,
            Some(Item::Ensure(_)) if link => Source::Link,
            _ => Source::Model,
        };
        let (by, count) = match source {
            Source::Proof | Source::Named => (CHECK, 1),
            Source::Link => (LINK, 1),
            _ => (MODEL, 0),
        };
        given.take(prop, true, count, by, source);
    }
    // A review names a test (`seeing`), a tie (of an item with ties) or
    // a link (`from`): of the system. Any other is of the model (the
    // user's I): it counts in the model column only.
    let model_reviews: Vec<usize> = ledger
        .reviews
        .iter()
        .enumerate()
        .filter(|(i, _)| !refused.contains(&Path::to(&["reviews", &i.to_string()])))
        .filter(|(_, r)| r.from.is_none() && r.seeing.is_empty() && index.prop_at(&r.prop).is_some())
        .map(|(i, _)| i)
        .collect();
    for (i, r) in ledger.reviews.iter().enumerate() {
        if refused.contains(&Path::to(&["reviews", &i.to_string()])) || model_reviews.contains(&i) {
            continue;
        }
        let props = match (&r.from, index.prop_at(&r.prop)) {
            (Some(from), _) => model::link(&index, &r.prop, from).into_iter().collect(),
            (None, Some(p)) => vec![p],
            (None, None) => model
                .ties
                .iter()
                .filter(|t| t.item == r.prop)
                .map(|t| t.prop())
                .collect(),
        };
        // Of a promise that rests on pieces, it is one piece more: the
        // promise follows from it with them, and is false without it.
        let rests = r.from.is_none() && !evidence::links(&index, &r.prop).is_empty();
        for p in props {
            let p = if rests { as_reviewed(&r.prop) } else { p };
            given.take(p, r.holds, 1, &r.by, Source::Review(i));
        }
        // With it, the promise no longer rests on a link no one reviewed:
        // that link gives it nothing the review does not.
        if rests && r.holds {
            for list in evidence::links(&index, &r.prop) {
                given.answered.extend(model::link(&index, &r.prop, &list).filter(|l| !reviewed.contains(l)));
            }
        }
    }
    // Each run that judged an ensure: what it said, and that it shows
    // the ensure, assumed until a review of the ensure seeing it answers.
    // A claim is a formula: a proof of it is of the claim itself, and no
    // one has to say that it shows it.
    for (i, s) in ledger.rulings.iter().enumerate() {
        if s.by == VERUS {
            if let (Some(claim), true) = (index.prop_at(&s.prop), s.passed) {
                given.take(claim, true, 1, VERUS, Source::Prover(i));
            }
            continue;
        }
        let Some(ensure) = index.prop_at(&s.prop) else {
            continue;
        };
        let who = judge(&s.by);
        // A checker says one verdict of each ensure, a word each: one
        // that fails says nothing of the others (ouivibe's 39). A test
        // passes or fails whole.
        let ran = Prop::Named(match s.by.starts_with("checker:") {
            true => format!("{who} says {} holds", s.prop),
            false => format!("{who} passed"),
        });
        given.take(ran.clone(), s.passed, 1, &s.by, Source::Ruling(i));
        let shows = Prop::Named(format!("{who} shows {}", s.prop));
        let review = ledger.reviews.iter().enumerate().find(|(j, r)| {
            r.from.is_none()
                && r.prop == s.prop
                && r.seeing.contains(&s.by)
                && !refused.contains(&Path::to(&["reviews", &j.to_string()]))
        });
        match review {
            Some((j, r)) => given.take(shows.clone(), r.holds, 1, &r.by, Source::Review(j)),
            None => given.take(shows.clone(), true, 1, SHOWS, Source::Shows),
        }
        given.write(
            format!("{}, shown by {who}", s.prop),
            vec![ran.clone(), shows.clone()],
            ensure.clone(),
        );
        given.write(
            format!("{}, against {who}, failed", s.prop),
            vec![Prop::Not(Box::new(ran)), shows],
            Prop::Not(Box::new(ensure)),
        );
        if !s.passed {
            let message = format!("{who} says `{}` fails: it counts against it, assuming it shows it", s.prop);
            given.finding(X015, &s.prop, message);
        }
    }
    // Measurements that say the same, by the same voice, are one, their
    // counts added: the same run written twice says nothing new apart.
    let mut read: Vec<(usize, Measurement)> = Vec::new();
    let mut same: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, m) in ledger.measurements.iter().enumerate() {
        if refused.contains(&Path::to(&["measurements", &i.to_string()])) {
            continue;
        }
        match read.iter_mut().find(|(_, r)| alike(r, m)) {
            Some((first, r)) => {
                r.count = r.count.saturating_add(m.count);
                same.entry(*first).or_insert_with(|| vec![*first]).push(i);
            }
            None => read.push((i, m.clone())),
        }
    }
    for (i, m) in &read {
        given.measurement(*i, m);
    }
    // Each test of an `evals` block: true when every row of it was
    // measured true, false when one was measured false.
    given.tests(&index);
    given.claims_held(ledger);
    let seen_by = std::mem::take(&mut given.seen_by);
    given.ties_held();
    // Code compiled from a body does what the body does, says Mitra's
    // compiler: evidence of the tie, whatever ran.
    for (i, t) in ledger.compiled.iter().enumerate() {
        if !refused.contains(&Path::to(&["compiled", &i.to_string()])) {
            given.take(t.prop(), true, 1, COMPILER, Source::Compiler(i));
            given.compiled.entry(t.item.to_string()).or_default().push(t.prop());
        }
    }
    // The model column, and what it lends the system: a claim the model
    // proves on every case, each case measured agreeing.
    let mut side = match settings.runs {
        true => crate::columns::side(model, &index, ledger, &model_reviews, &given.ways, &given.whole(), settings),
        false => crate::columns::Side::default(),
    };
    side.shown = settings.asks;
    let mut e2e: Vec<(Path, bool)> = vec![];
    // Each test of an `evals` block is end to end too: measured when
    // every row of it was (a taking of the test), else asked for.
    let mut tests_never = vec![];
    for (at, item) in &index.items {
        if !matches!(item, crate::model::Item::Test) {
            continue;
        }
        let named = Prop::Named(at.to_string());
        // A run of the system: what the model's own run gives is not one.
        let took = given
            .takings
            .iter()
            .any(|t| t.prop == named && !matches!(given.sources.get(t), Some(Source::Model)));
        if !took {
            tests_never.push(Ask {
                code: X021,
                at: at.clone(),
                from: None,
                message: format!(
                    "the test `{}` was never run on the system: no measured run gave each of its rows",
                    at.names.last().cloned().unwrap_or_default()
                ),
                line: format!("tied `// mitra: implements {at}`, measuring each call its `when`s make"),
                blocking: settings.e2e_blocking,
            });
        }
        e2e.push((at.clone(), took));
    }
    side.asks.splice(0..0, tests_never);
    for c in side.columns.iter().filter(|c| c.lent) {
        given.lent(c, &world);
    }
    let mut carried = BTreeMap::new();
    for c in side.columns.iter().filter(|c| c.compiled) {
        given.carried(c, &world, &mut carried);
    }
    let Given {
        takings,
        sources,
        rules,
        written,
        mut findings,
        observed,
        open,
        rising,
        doubting,
        forward,
        answered,
        ..
    } = given;
    let mut hints = observations(model, observed, &mut findings);
    hints.extend(open);
    // Judge.
    let names: Vec<Prop> = rules.keys().map(|n| Prop::Named(n.clone())).collect();
    let judgement = Judgement::with(rules).unwrap_or_else(|_| index.judgement.clone());
    let props = model::props(model);
    let mut grouped: BTreeMap<Prop, Vec<Taking>> = BTreeMap::new();
    let mut evidence: BTreeMap<Prop, Vec<Taking>> = BTreeMap::new();
    for t in takings {
        if t.by != MODEL && t.by != CHECK {
            evidence.entry(t.prop.clone()).or_default().push(t.clone());
        }
        grouped.entry(t.prop.clone()).or_default().push(t);
    }
    let mut judge = Judge {
        judgement,
        opinions: BTreeMap::new(),
        changed: Changed::default(),
        stopped: BTreeSet::new(),
        answered,
        alike: BTreeMap::new(),
    };
    for (p, ts) in grouped {
        if let Some(o) = Opinion::taken(p, ts) {
            judge.add(o);
        }
    }
    let mut rule_props: BTreeSet<Prop> = props.iter().map(|(_, p)| p.clone()).collect();
    rule_props.extend(names);
    // Those that carry a contradiction up are read apart, below.
    rule_props.retain(|p| judge.judgement.premises(p).is_some() && !rising.contains(p) && !doubting.contains(p));
    let rule_props: Vec<Prop> = rule_props.into_iter().collect();
    let quantified: Vec<Prop> = props
        .iter()
        .map(|(_, p)| p.clone())
        .filter(|p| matches!(p, Prop::All { .. } | Prop::Any { .. }))
        .collect::<BTreeSet<Prop>>()
        .into_iter()
        .collect();
    for q in &quantified {
        if let Some(point) = undecided(q, settings) {
            let at = props.iter().find(|(_, p)| p == q).map(|(at, _)| at.clone());
            let (Prop::All { over, .. } | Prop::Any { over, .. }) = q else {
                continue;
            };
            findings.push(Finding {
                code: X009,
                at: at.unwrap_or_else(|| Path::to(&["explain"])),
                message: format!(
                    "`{}`: the condition of the set {} was not read to its end at {} (a budget reached, or a call with no value there): whether that point is in it is not known, so it is given nothing from its points",
                    print::print_prop(q),
                    print::print_set(over),
                    print::values(&point)
                ),
            });
            continue;
        }
        if none_in(q, settings) {
            let at = props.iter().find(|(_, p)| p == q).map(|(at, _)| at.clone());
            let (Prop::All { over, .. } | Prop::Any { over, .. }) = q else {
                continue;
            };
            let (said, value) = match q {
                Prop::All { .. } => ("all", "true"),
                _ => ("any", "false"),
            };
            findings.push(Finding {
                code: X013,
                at: at.unwrap_or_else(|| Path::to(&["explain"])),
                message: format!(
                    "`{}`: no point is in the set {}: the {said} would be {value} with no point to read, so it is given nothing from its points",
                    print::print_prop(q),
                    print::print_set(over)
                ),
            });
            continue;
        }
        if let Some(o) = judge.cases(q, &evidence, settings) {
            judge.add(o);
        }
    }
    // What is found false of the pieces, without what a promise found
    // false says of them by its link: that is what goes up.
    let links: BTreeSet<Prop> = index
        .items
        .keys()
        .flat_map(|at| evidence::links(&index, at).into_iter().filter_map(|list| model::link(&index, at, &list)).collect::<Vec<_>>())
        .collect();
    let one_way: BTreeSet<Prop> = forward.iter().chain(&links).cloned().collect();
    let mut done = judge.run(&rule_props, &quantified, &one_way, settings);
    let found = judge.opinions.clone();
    done &= judge.run(&rising, &[], &rising.iter().cloned().collect(), settings);
    let risen = std::mem::replace(&mut judge.opinions, found);
    done &= judge.run(&rule_props, &quantified, &forward, settings);
    for (_, o) in risen {
        judge.add(o);
    }
    done &= judge.run(&doubting, &[], &doubting.iter().cloned().collect(), settings);
    for t in &judge.stopped {
        findings.push(Finding {
            code: X006,
            at: Path::to(&["explain"]),
            message: format!(
                "rule `{}`: its premises came to rest on more than {} sets of takings together, and it was left out from then on: what follows from it may not be said; raise `rests` in `[explain]` of mitra.toml, or rest it on fewer premises (an ensure from fewer requires)",
                print::print_prop(t),
                settings.rests
            ),
        });
    }
    if !done {
        findings.push(Finding {
            code: X006,
            at: Path::to(&["explain"]),
            message: format!(
                "judging stopped after {} rounds: what follows further is not said; raise `rounds` in `[explain]` of mitra.toml",
                settings.rounds
            ),
        });
    }
    // Verdicts.
    let mut waiting = BTreeMap::new();
    let mut verdicts = Vec::new();
    let mut seen = BTreeSet::new();
    for (at, prop) in props.into_iter().chain(written) {
        if !seen.insert(prop.clone()) {
            continue;
        }
        let opinion = judge.opinion(&prop);
        let verdict = verdict(opinion.as_ref(), world.contains(&prop));
        if let (Verdict::Unsupported, Some(links)) = (&verdict, opinion.as_ref().and_then(left_to_review)) {
            waiting.insert(prop.clone(), links);
        }
        verdicts.push(Verdicted { at, prop, verdict });
    }
    let held_back = held_back(&index, &verdicts);
    findings.sort();
    findings.dedup();
    // The links to review first are those the most verdicts assume.
    let (mut asks, answered) = asked(model, ledger, &refused);
    let reviewed = (answered, answered + asks.len());
    let assuming = |link: &Prop| waiting.values().filter(|links| links.contains(link)).count();
    asks.sort_by_key(|a| {
        let link = a
            .from
            .as_ref()
            .and_then(|from| model::link(&index, &a.at, from));
        std::cmp::Reverse(link.map_or(0, |l| assuming(&l)))
    });
    // How strong each promise stands, and what would make it stronger
    // (X023): after the tests never run, before the others.
    let proved: BTreeSet<Path> = side
        .columns
        .iter()
        .filter(|c| c.said == crate::columns::Said::Proved)
        .map(|c| c.at.clone())
        .collect();
    let judged = crate::strength::Judged { verdicts: &verdicts, opinions: &judge.opinions, sources: &sources };
    let trust = crate::trust::Trust::of(crate::trust::Read {
        model,
        index: &index,
        ledger,
        refused: &refused,
        verdicts: &verdicts,
        opinions: &judge.opinions,
        sources: &sources,
        world: &world,
        numbers: &settings.numbers,
        kept: &seen_by,
        carried: &carried,
    });
    let strengths = crate::strength::strengths(model, &index, ledger, &refused, &judged, &proved, &trust, &settings.numbers);
    let promises = crate::strength::promises(model, &index).len();
    let stronger: Vec<Ask> = crate::strength::promises(model, &index)
        .iter()
        .filter_map(|at| {
            let s = strengths.iter().find(|s| &s.at == at);
            stronger(model, &index, at, s, &verdicts, &waiting, settings.strength_blocking)
        })
        .collect();
    let never = side.asks.iter().take_while(|a| a.code == X021).count();
    side.asks.splice(never..never, stronger);
    Explanation {
        verdicts,
        opinions: judge.opinions,
        sources,
        same,
        alike: judge.alike,
        findings,
        hints,
        asks,
        model: side,
        model_reviews,
        e2e,
        reviewed,
        trust,
        waiting,
        strengths,
        promises,
        held_back,
    }
}

/// Each promise that rests on pieces and does not stand, with the first
/// of them that does not either: a false one before a gap.
fn held_back(index: &Index, verdicts: &[Verdicted]) -> BTreeMap<Path, (Path, bool)> {
    let of: BTreeMap<&Prop, &Verdict> = verdicts.iter().map(|v| (&v.prop, &v.verdict)).collect();
    // Whether the statement at `at` is false, or a gap; None: it stands.
    let falls = |at: &Path| match index.prop_at(at).map(|p| of.get(&p)) {
        Some(Some(Verdict::Contradicted { .. })) => Some(true),
        Some(Some(Verdict::Unsupported)) => Some(false),
        _ => None,
    };
    let mut out = BTreeMap::new();
    for at in index.items.keys() {
        let pieces = evidence::links(index, at).concat();
        let first = |broken: bool| pieces.iter().find(|p| falls(p) == Some(broken)).map(|p| (p.clone(), broken));
        if falls(at).is_none() {
            continue;
        }
        if let Some(piece) = first(true).or_else(|| first(false)) {
            out.insert(at.clone(), piece);
        }
    }
    out
}

/// What the promise at `at` waits for when links no one reviewed are all
/// that keeps it from standing: the review of its own link, or of the
/// first below it.
fn waits(model: &Model, index: &Index, at: &Path, links: &[Prop], blocking: bool) -> Ask {
    let lists = |of: &Path| evidence::links(index, of);
    let of = |p: &Prop| match p {
        Prop::Implies { subject, .. } => Some(Path::to(&subject.split("::").collect::<Vec<_>>())),
        _ => None,
    };
    let own = links.iter().find(|p| of(p).as_ref() == Some(at)).or(links.first());
    let to = own.and_then(of).unwrap_or_else(|| at.clone());
    let from = lists(&to).into_iter().find(|list| model::link(index, &to, list).as_ref() == own).unwrap_or_default();
    let whole: Vec<String> = from.iter().map(|p| p.to_string()).collect();
    let mut why = match &to == at {
        true if from.is_empty() => "what shows it waits for a review".to_string(),
        true => "no one reviewed that its `from` covers its sentence".to_string(),
        false => format!("no one reviewed that the `from` of `{to}`, which it rests on, covers its sentence"),
    };
    if links.len() > 1 {
        why.push_str(&format!(", and {} more links wait below it", links.len() - 1));
    }
    let line = match from.is_empty() {
        true => format!("review that `{to}` is shown, as X012 writes it"),
        false => format!(
            "once you read that its `from` covers its sentence, write in the store `review {to} from ({}) holds by \"human:<name>\" at {:?};`",
            whole.join(", "),
            crate::pin::Pins::of(model).pin_of(&to, Some(&from))
        ),
    };
    Ask { code: X023, at: at.clone(), from: Some(from), message: format!("the promise `{at}` is unsupported: {why}"), line, blocking }
}

/// What would make the promise at `at` stronger (X023), the next piece
/// first: none when it is strong. A promise no evidence holds is asked
/// for its evals as one that is fragile.
fn stronger(
    model: &Model,
    index: &Index,
    at: &Path,
    s: Option<&crate::strength::Strengthened>,
    verdicts: &[Verdicted],
    waiting: &BTreeMap<Prop, Vec<Prop>>,
    blocking: bool,
) -> Option<Ask> {
    use crate::strength::{Kind as Of, Strength};
    let held = verdicts.iter().find(|v| v.prop == Prop::Named(at.to_string())).map(|v| &v.verdict);
    let (word, missing, kinds, voices, from, functions) = match s {
        Some(s) if s.strength == Strength::Strong => return None,
        Some(s) => (s.strength.to_string(), s.missing(), s.kinds.clone(), s.voices.clone(), s.from.clone(), s.functions.clone()),
        None => {
            let lists = match index.items.get(at) {
                Some(Item::Ensure(e)) => e.from.clone(),
                _ => vec![],
            };
            let from = lists.first().cloned().unwrap_or_default();
            let functions = crate::strength::functions_of(index, &from);
            let why = match held {
                Some(Verdict::Contradicted { .. }) => "contradicted",
                _ => "unsupported",
            };
            let missing = vec!["no evals of its own measured on the system".to_string()];
            (why.to_string(), missing, BTreeSet::new(), vec![], from, functions)
        }
    };
    if let Some(links) = waiting.get(&Prop::Named(at.to_string())).filter(|_| s.is_none()) {
        return Some(waits(model, index, at, links, blocking));
    }
    let of_its_link = s.and_then(|s| s.weakest.as_ref()).is_some_and(|(name, _)| name.starts_with(&format!("the from of {at}")));
    let name = at.names.last().cloned().unwrap_or_default();
    let part = Path { names: at.names[..at.names.len().saturating_sub(1)].to_vec() };
    let short = |p: &Path| -> String {
        match p.names.starts_with(&part.names) && p.names.len() > part.names.len() {
            true => p.names[part.names.len()..].join("::"),
            false => p.to_string(),
        }
    };
    let tests: Vec<&Path> = from.iter().filter(|p| matches!(index.items.get(*p), Some(Item::Test))).collect();
    let listed: Vec<String> = from.iter().map(short).collect();
    let whole: Vec<String> = from.iter().map(|p| p.to_string()).collect();
    let line = if !kinds.contains(&Of::Scenario) {
        match tests.first() {
            // Its evals stand, unmeasured: run them on the system.
            Some(t) => {
                let environment = model.parts.iter().any(|p| p.name == part.to_string() && p.kind == Kind::Environment);
                match environment {
                    true => format!(
                        "play `{part}` live or on replays in the evals of `{}` (`live {part};`), and run that test on the system, tied `// mitra: implements {t}`",
                        short(t)
                    ),
                    false => format!("run `{}` on the system: a test of the code tied `// mitra: implements {t}`, measuring each call its `when`s make", short(t)),
                }
            }
            None => {
                let block = crate::strength::scenario(model, index, &name, functions.first());
                let mut with = listed.clone();
                with.push(format!("{name}_scenarios"));
                let prose = model
                    .parts
                    .iter()
                    .filter(|p| p.name == part.to_string())
                    .flat_map(|p| &p.ensures)
                    .find(|e| e.name == name)
                    .map(|e| e.prose.clone())
                    .unwrap_or_default();
                format!("write a scenario and rest the promise on it:\n{block}\nensure {name}: \"{prose}\" from ({});", with.join(", "))
            }
        }
    } else if voices.is_empty() && !from.is_empty() {
        format!("once you read that its `from` covers its sentence, write in the store `review {at} from ({}) holds by \"human:<name>\" at {:?};`", whole.join(", "), crate::pin::Pins::of(model).pin_of(at, Some(&from)))
    } else if !kinds.contains(&Of::Measure) {
        "measure what it rests on: a test of the code tied to a function a claim of it is of (`// mitra: implements …`)".to_string()
    } else if !kinds.contains(&Of::Proof) {
        "prove what it rests on: a claim of a function with a body that `mitra check` holds on every path, in its `from`".to_string()
    } else if !from.is_empty() && (voices.len() == 1 || of_its_link) {
        let nth = if voices.len() == 1 { "a second voice" } else { "another voice" };
        format!("{nth} reads its `from`: `review {at} from ({}) holds by \"human:<another>\" at {:?};`", whole.join(", "), crate::pin::Pins::of(model).pin_of(at, Some(&from)))
    } else {
        "strengthen first what it rests on, above".to_string()
    };
    Some(Ask {
        code: X023,
        at: at.clone(),
        from: Some(from),
        message: format!("the promise `{at}` is {word}: {}", missing.join("; ")),
        line,
        blocking,
    })
}

/// How far the evidence climbs, rung by rung (the user's D and E,
/// 2026-12-06): each counts only once the ones below it are complete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ladder {
    /// Well formed, and no evidence refused: how many refused.
    pub refused: usize,
    /// The tests that ran, and those that failed; none when none ran.
    pub tests: Option<(usize, usize)>,
    /// Tests tied to the model (their rows) that were ignored:
    /// they show nothing either way, and the rung waits on them (the
    /// user's choice, 2026-12-21, finding 45 J2).
    pub ignored: usize,
    /// Functions of the code written the prover did not prove; none when
    /// it did not run to its end (the user's A4, 2026-12-23: loud, and
    /// not against the claim).
    pub unproved: Option<usize>,
    /// Contradictions: of the system, of the model.
    pub contradicted: (usize, usize),
    /// Promises that are strong, of all (std's left out).
    pub strong: (usize, usize),
    /// Cases of proved claims measured agreeing, of all, each function's
    /// once.
    pub cases: (usize, usize),
    /// Reviews answered, of those the model needs.
    pub reviewed: (usize, usize),
}

impl Ladder {
    pub fn of(e: &Explanation, refused: usize, tests: Option<(usize, usize)>) -> Ladder {
        let system = e.verdicts.iter().filter(|v| matches!(v.verdict, Verdict::Contradicted { .. })).count();
        let model = e.model.columns.iter().filter(|c| matches!(c.said, crate::columns::Said::Contradicted { .. })).count();
        let mut cases: BTreeMap<Path, (usize, usize)> = BTreeMap::new();
        // Of a function compiled, no case is left to measure.
        for c in e.model.columns.iter().filter(|c| c.said == crate::columns::Said::Proved && !c.compiled) {
            if let Some(k) = &c.cases {
                let owner = Path { names: c.at.names[..c.at.names.len() - 1].to_vec() };
                cases.insert(owner, (k.measured, k.read));
            }
        }
        let sum = cases.values().fold((0, 0), |(a, b), (m, n)| (a + m, b + n));
        Ladder {
            refused,
            tests,
            ignored: 0,
            unproved: Some(0),
            contradicted: (system, model),
            strong: (
                e.strengths.iter().filter(|s| s.strength == crate::strength::Strength::Strong).count(),
                e.promises,
            ),
            cases: sum,
            reviewed: e.reviewed,
        }
    }
    /// With `n` tied tests ignored.
    pub fn ignoring(self, n: usize) -> Ladder {
        Ladder { ignored: n, ..self }
    }
    /// With `n` functions the prover did not prove, none when it did not run.
    pub fn unproved(self, n: Option<usize>) -> Ladder {
        Ladder { unproved: n, ..self }
    }
    /// Each rung, said, and whether it is complete.
    pub fn rungs(&self) -> Vec<(String, bool)> {
        let count = |name: &str, (m, n): (usize, usize)| (format!("{name} {m}/{n}"), m == n);
        vec![
            match self.refused {
                0 => ("clean".to_string(), true),
                n => (format!("clean: {n} refused"), false),
            },
            {
                let mut left = match self.tests {
                    None => vec!["no test ran".to_string()],
                    Some((_, 0)) if self.ignored > 0 => vec![ignored(self.ignored)],
                    Some((_, 0)) => vec![],
                    Some((_, f)) => vec![format!("{f} failed")],
                };
                match self.unproved {
                    Some(0) => {}
                    Some(1) => left.push("1 proof failed".to_string()),
                    Some(n) => left.push(format!("{n} proofs failed")),
                    None => left.push("the prover did not run".to_string()),
                }
                match left.is_empty() {
                    true => ("tested".to_string(), true),
                    false => (format!("tested: {}", left.join(" and ")), false),
                }
            },
            match self.contradicted {
                (0, 0) => ("consistent".to_string(), true),
                (s, m) => (format!("consistent: {s} contradicted in the system and {m} in the model"), false),
            },
            count("cases", self.cases),
            count("reviewed", self.reviewed),
            count("strong", self.strong),
        ]
    }
}

/// `1 tied test ignored`, `2 tied tests ignored`.
pub fn ignored(n: usize) -> String {
    match n {
        1 => "1 tied test ignored".to_string(),
        n => format!("{n} tied tests ignored"),
    }
}

impl std::fmt::Display for Ladder {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let rungs = self.rungs();
        let said: Vec<&str> = rungs.iter().map(|(s, _)| s.as_str()).collect();
        let stands = rungs.iter().take_while(|(_, done)| *done).count();
        let at = match stands {
            0 => "stands on nothing yet".to_string(),
            k => format!("stands on {}", rungs[k - 1].0.split([':', ' ']).next().unwrap_or_default()),
        };
        let next = match rungs.get(stands) {
            Some((s, _)) => format!("; next: {}", s.split([':', ' ']).next().unwrap_or_default()),
            None => String::new(),
        };
        write!(f, "ladder: {} ({at}{next})", said.join(", "))
    }
}

/// The reviews the model needs and the ledger does not give (X012).
/// A link, an ensure from a list, is only the model's word until a
/// voice reviews it; an ensure said only in words, with nothing below
/// it, likewise. A require from an ensure is that ensure, named: it is
/// not asked for. A review that holds or fails
/// answers it: someone looked. A refused one does not.
pub fn asks(model: &Model, ledger: &Ledger, refused: &BTreeSet<Path>) -> Vec<Ask> {
    asked(model, ledger, refused).0
}

/// The reviews asked, and how many the ledger already answers.
fn asked(model: &Model, ledger: &Ledger, refused: &BTreeSet<Path>) -> (Vec<Ask>, usize) {
    let mut answered = 0;
    let index = Index::of(model);
    // Each ask ends with the pin of what is read now (`crate::pin`).
    let pins = crate::pin::Pins::of(model);
    let reviewed: BTreeSet<(&Path, &Option<Vec<Path>>)> = ledger
        .reviews
        .iter()
        .enumerate()
        .filter(|(i, _)| !refused.contains(&Path::to(&["reviews", &i.to_string()])))
        .map(|(_, r)| (&r.prop, &r.from))
        .collect();
    let mut asks = Vec::new();
    for (at, item) in &index.items {
        // A require from an ensure is that ensure, named: no words of
        // its own, so its link is not asked for (a review may still
        // name it).
        let links = match item {
            Item::Ensure(_) => evidence::links(&index, at),
            _ => vec![],
        };
        for list in &links {
            let from = Some(list.clone());
            if model::link(&index, at, list).is_none() {
                continue;
            }
            if reviewed.contains(&(at, &from)) {
                answered += 1;
                continue;
            }
            let names: Vec<String> = list.iter().map(|p| p.to_string()).collect();
            let names = names.join(", ");
            let written = match links.len() {
                1 => "from".to_string(),
                _ => format!("from ({names})"),
            };
            let what = match list.len() {
                1 => format!("that `{names}` gives `{at}`"),
                _ => format!("that ({names}) together give `{at}`"),
            };
            asks.push(Ask {
                code: X012,
                at: at.clone(),
                from,
                message: format!("Mitra takes {what} as written, with no review: what rests on it is unsupported; review the link"),
                line: format!("review {at} {written} holds by \"human:<name>\" at {:?};", pins.pin_of(at, Some(list))),
                blocking: false,
            });
        }
        // A run that judged it: that it shows the sentence, until a
        // review of the ensure seeing the run says so (finding 1).
        for s in ledger.rulings.iter().filter(|s| &s.prop == at && s.by != VERUS) {
            let seen = ledger.reviews.iter().enumerate().any(|(j, r)| {
                r.from.is_none()
                    && &r.prop == at
                    && r.seeing.contains(&s.by)
                    && !refused.contains(&Path::to(&["reviews", &j.to_string()]))
            });
            if seen {
                answered += 1;
                continue;
            }
            let who = judge(&s.by);
            let why = match s.by.starts_with("checker:") {
                true => "as it says",
                false => "as a review saw it",
            };
            asks.push(Ask {
                code: X012,
                at: at.clone(),
                from: None,
                message: format!(
                    "Mitra assumes {who} shows `{at}`, {why}, with no review: what rests on it is unsupported; review that it does"
                ),
                line: format!("review {at} holds by \"human:<name>\" seeing \"{}\" at {:?};", s.by, pins.pin_of(at, None)),
                blocking: false,
            });
        }
    }
    (asks, answered)
}

/// Two measurements that say the same, by the same voice, whatever
/// their counts: the same inputs and outputs, in any order.
fn alike(a: &Measurement, b: &Measurement) -> bool {
    let sorted = |ports: &[(Path, Value)]| {
        let mut ports = ports.to_vec();
        ports.sort();
        ports
    };
    a.seen == b.seen
        && a.by == b.by
        && sorted(&a.inputs) == sorted(&b.inputs)
        && sorted(&a.outputs) == sorted(&b.outputs)
        && a.effects == b.effects
        && a.world == b.world
}

/// What the reviews of a promise say, one piece of it.
fn as_reviewed(at: &Path) -> Prop {
    Prop::Named(format!("{at}, as reviewed"))
}

/// The functions an expression calls, and those they call in turn, and
/// the names it reads itself.
pub(crate) fn reached(index: &Index, e: &Expression<Op>) -> (BTreeSet<String>, BTreeSet<String>) {
    let (mut calls, mut names) = (BTreeSet::new(), BTreeSet::new());
    let mut todo = vec![(e, true)];
    while let Some((e, own)) = todo.pop() {
        match e {
            Expression::Name(n) if own => {
                names.insert(n.clone());
            }
            Expression::Name(_) => {}
            Expression::Apply(op, args) => {
                if let Op::Call(f, _) = op {
                    if calls.insert(f.clone()) {
                        if let Some(b) = index.functions.get(f).and_then(|g| g.body.as_ref()) {
                            todo.push((b, false));
                        }
                    }
                }
                todo.extend(args.iter().map(|a| (&a.body, own)));
            }
        }
    }
    (calls, names)
}

/// The boundaries of the model: what it claims of what we can't change.
/// Each require said in words, and each claim that speaks of what a
/// function of an environment with no body gives: its own, one of its
/// part, a law of a contract it implements, or one of a record it gives.
/// A claim on its input alone is what our calls owe it, and one that
/// also reads code of ours no one wrote is ours: neither is one.
fn of_the_world(model: &Model, index: &Index) -> BTreeSet<Prop> {
    let environments: BTreeSet<&str> = model.parts.iter().filter(|p| p.kind == Kind::Environment).map(|p| p.name.as_str()).collect();
    let of_env = |f: &str| f.rsplit_once("::").is_some_and(|(p, _)| environments.contains(p));
    let opaque = |f: &str| index.functions.get(f).is_some_and(|f| f.body.is_none());
    let speaks = |holds: &Expression<Op>, own: Option<&str>| {
        let (calls, names) = reached(index, holds);
        let world = calls.iter().any(|f| of_env(f) && opaque(f)) || own.is_some_and(|n| names.contains(n));
        world && !calls.iter().any(|f| !of_env(f) && opaque(f))
    };
    let mut out: BTreeSet<Prop> = index
        .items
        .iter()
        .filter(|(_, item)| matches!(item, Item::Require(r) if matches!(r.from, model::Source::Prose(_))))
        .map(|(at, _)| Prop::Named(at.to_string()))
        .collect();
    let mut take = |p: Path| {
        out.insert(Prop::Named(p.to_string()));
    };
    for part in model.parts.iter().filter(|p| p.kind == Kind::Environment) {
        let at = Path::to(&[&part.name]);
        for f in part.functions.iter().filter(|f| f.body.is_none() && !part.tests.contains(&f.name)) {
            for c in f.claims.iter().filter(|c| speaks(&c.holds, Some(&f.gives.0))) {
                take(at.then(&f.name).then(&c.name));
            }
        }
        for c in part.claims.iter().filter(|c| speaks(&c.holds, None)) {
            take(at.then(&c.name));
        }
        for i in &part.implements {
            let (Some(c), Some(first)) = (index.contracts.get(i.contract.as_str()), i.functions.first()) else { continue };
            if i.functions.iter().all(|f| opaque(&at.then(f).to_string())) {
                for law in &c.claims {
                    take(at.then(first).then(&i.contract).then(&law.name));
                }
            }
        }
        for r in &part.records {
            let given = part.functions.iter().any(|f| f.body.is_none() && crate::trust::names(&f.gives.1, &r.name));
            for c in r.claims.iter().filter(|_| given) {
                take(at.then(model::own(&r.name)).then(&c.name));
            }
        }
    }
    out
}

/// What a taking says is false: a tie a review denies, among others.
fn denied(takings: &[Taking]) -> BTreeSet<Prop> {
    takings.iter().filter(|t| !t.value).map(|t| t.prop.clone()).collect()
}

/// What the proof of a claim of a compiled function takes of the code.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Through {
    /// The functions compiled, it and those it reaches.
    pub compiled: BTreeSet<String>,
    /// Those it reaches that the model gives no body, written by someone.
    pub written: BTreeSet<String>,
    /// The claims of those: what the proof reads of them.
    pub claims: Vec<Path>,
}

/// That the code decides a claim's function as the model does, each case
/// of it measured: what lends a proof of the claim to the system.
pub(crate) fn as_the_model(at: &Path) -> Prop {
    Prop::Named(format!("{at}, the code decides as the model"))
}

/// Whether a taking is more than the model's own word: evidence, a
/// check, or what is assumed of the world.
pub(crate) fn evidenced(t: &Taking) -> bool {
    ![MODEL, LINK, SHOWS].contains(&t.by.as_str())
}

/// The links no one reviewed that alone keep an unsupported proposition
/// from being explained, the fewest: `None` when more is missing.
fn left_to_review(o: &Opinion) -> Option<Vec<Prop>> {
    o.rests_for()
        .iter()
        .filter(|rest| rest.iter().all(|t| t.by != MODEL))
        .map(|rest| rest.iter().filter(|t| !evidenced(t)).map(|t| t.prop.clone()).collect::<Vec<_>>())
        .min_by(|a, b| (a.len(), a).cmp(&(b.len(), b)))
}

/// The verdict an opinion gives of a piece, a boundary or one of ours.
fn verdict(opinion: Option<&Opinion>, boundary: bool) -> Verdict {
    if let Some(o) = opinion.filter(|o| !o.rests_against().is_empty()) {
        return Verdict::Contradicted { against: o.rests_against().clone() };
    }
    if boundary {
        return Verdict::Assumed;
    }
    match opinion.is_some_and(|o| o.rests_for().iter().any(|rest| rest.iter().all(evidenced))) {
        true => Verdict::Explained,
        false => Verdict::Unsupported,
    }
}

/// Each function and point a measurement saw the system give at.
fn measured_points(index: &Index, ledger: &Ledger) -> BTreeSet<(String, Vec<Value>)> {
    let mut points = BTreeSet::new();
    for m in ledger.measurements.iter().filter(|m| m.seen) {
        let given: BTreeMap<&Path, &Value> = m.inputs.iter().map(|(p, v)| (p, v)).collect();
        for (o, _) in &m.outputs {
            let Some(port) = port(index, o) else { continue };
            let args: Option<Vec<Value>> = port
                .function
                .takes
                .iter()
                .map(|(n, _)| given.get(&port.at.then(n)).map(|v| (*v).clone()))
                .collect();
            if let Some(args) = args {
                points.insert((port.at.to_string(), args));
            }
        }
    }
    points
}

/// What opaque functions gave where nothing said what they should: by
/// function and point, each measurement and the value it saw.
type Observed = BTreeMap<(Path, Vec<Value>), Vec<(usize, Value)>>;
/// A test of an `evals` block judged on what the system gave.
struct Ran {
    /// Whether every row's `then`s held.
    value: bool,
    /// The fewest runs of a call it read, the first such voice and its
    /// measurement.
    count: u64,
    by: String,
    first: usize,
    /// Each call it read: the function, and the point.
    read: Vec<(String, Vec<Value>)>,
}
/// A point, and each value seen there.
type Seen = (Vec<Value>, Vec<Value>);

/// What explain reads from the model and the ledger, as it goes.
struct Given<'a, 'm> {
    index: &'a Index<'m>,
    model: &'m Model,
    library: &'a Calls,
    takings: Vec<Taking>,
    sources: BTreeMap<Taking, Source>,
    /// Every rule judgement will know: the model's, and those written to
    /// link a measurement to it.
    rules: BTreeMap<String, Definition>,
    /// The propositions measurements wrote, each with its path.
    written: Vec<(Path, Prop)>,
    findings: Vec<Finding>,
    /// What opaque functions gave where nothing said what they should:
    /// by function and point, each measurement and value.
    observed: Observed,
    /// Each function and point a test saw it give at: there, what its
    /// claims say is read from what it gave, not from a caller's run.
    measured: BTreeSet<(String, Vec<Value>)>,
    /// Each measured run of a function with a body: the function, the
    /// way its own `if`s and `match`es went in the model's replay, and
    /// whether the system gave what the model does there.
    ways: Vec<crate::columns::Way>,
    /// How many points an `all` of a claim is drawn at (`Settings::points`).
    points: usize,
    /// How a value is read through the claims of a function with no body.
    agree: &'a crate::agree::Settings,
    /// Each measurement those claims leave open (X024).
    open: Vec<Hint>,
    /// What the system gave, by function, point and world: each with the
    /// measurement, its voice and count. A test of an evals block is
    /// judged on it when its own rows were not measured.
    system: Vec<Gave>,
    /// The rules that carry a contradiction from a piece up to its
    /// promise, and from a promise to the review of it.
    rising: Vec<Prop>,
    doubting: Vec<Prop>,
    /// The rules read forward only: those that give a promise by its
    /// review say nothing back of the pieces.
    forward: BTreeSet<Prop>,
    /// The links no one reviewed of a promise someone did: read back
    /// only.
    answered: BTreeSet<Prop>,
    /// What each measured run says of each claim it read: whether it held,
    /// the measurement, its voice and its count.
    held: BTreeMap<Path, Vec<(bool, usize, String, u64)>>,
    /// The claims of those seen kept, and at no point broken: who saw
    /// each run, be it one that called their function through another.
    seen_by: BTreeMap<Prop, BTreeSet<String>>,
    /// The ties to code Mitra compiled, by function.
    compiled: BTreeMap<String, Vec<Prop>>,
}

/// What the system gave for a function at a point, in a world: the
/// measurement it was read from, its voice and its count.
struct Gave {
    function: String,
    point: Vec<Value>,
    world: judgement::World,
    value: Value,
    measurement: usize,
    by: String,
    count: u64,
}

impl Given<'_, '_> {
    /// Each test of an `evals` block, from what its rows' measurements
    /// took: false when one row was measured wrong, true when every row
    /// was measured right (each at its own point), else nothing.
    fn tests(&mut self, index: &crate::model::Index) {
        for (at, item) in &index.items {
            if !matches!(item, crate::model::Item::Test) {
                continue;
            }
            let path = at.to_string();
            let Some(f) = index.functions.get(&path) else { continue };
            let rows: Vec<&Taking> = self
                .takings
                .iter()
                .filter(|t| matches!(&t.prop, Prop::Correct { function, .. } if *function == path))
                .collect();
            let source = |g: &Self, t: &Taking| g.sources.get(t).copied().unwrap_or(Source::Written);
            // What a pass is worth: the weakest world the test was played
            // in, said beside its voice (`test:t on stubs`).
            let worlds = self
                .model
                .parts
                .iter()
                .filter(|p| at.names.first() == Some(&p.name))
                .flat_map(|p| p.worlds.iter().filter(|(t, _, _)| at.names.get(1) == Some(t)).map(|(_, _, w)| w))
                .min();
            let on = |by: String| match worlds {
                Some(crate::model::World::Stub) => format!("{by} on stubs"),
                Some(crate::model::World::Replay(_)) => format!("{by} on replays"),
                Some(crate::model::World::Live) => format!("{by} live"),
                None => by,
            };
            if let Some(wrong) = rows.iter().find(|t| !t.value) {
                let (count, by, src) = (wrong.count, on(wrong.by.clone()), source(self, wrong));
                self.take(Prop::Named(path), false, count, &by, src);
                continue;
            }
            let mut points = BTreeSet::new();
            for t in &rows {
                if let Prop::Correct { at, .. } = &t.prop {
                    points.insert(format!("{at:?}"));
                }
            }
            if f.facts.is_empty() || points.len() < f.facts.len() {
                // Its rows not measured as such: the system's run of its
                // `when`s, read by its `then`s.
                if let Some(Ran { value, count, by, first: i, read }) = self.on_system(&path, f) {
                    // What it read of a function with no body is read.
                    for (g, point) in read {
                        self.observed.remove(&(Path::to(&g.split("::").collect::<Vec<_>>()), point));
                    }
                    self.take(Prop::Named(path), value, count, &on(by), Source::Measurement(i));
                }
                continue;
            }
            let first = rows[0];
            let count = rows.iter().map(|t| t.count).min().unwrap_or(1);
            let (by, src) = (on(first.by.clone()), source(self, first));
            self.take(Prop::Named(path), true, count, &by, src);
        }
    }

    /// The test `path` (its function `f`) judged on what the system
    /// gave, as a test of the code tied to it measured: each of its rows run by the model with the value the system
    /// gave for each call of its `when`s, in a world holding the row's
    /// givens. Only when every call of every row's `when`s was measured:
    /// false when a row's `then`s fail, else true.
    fn on_system(&self, path: &str, f: &Function) -> Option<Ran> {
        let body = f.body.as_ref()?;
        let whens = whens(body);
        if whens.is_empty() {
            return None;
        }
        // Only what a test of the code tied to this one measured: a unit
        // test of the same call is a measure, never the scenario run.
        let tied: BTreeSet<&str> = self
            .model
            .ties
            .iter()
            .filter(|t| t.item.to_string() == path)
            .filter_map(|t| t.at.path.last().map(String::as_str))
            .collect();
        let by_tied = |by: &str| {
            by.strip_prefix("test:")
                .and_then(|t| t.rsplit("::").next())
                .is_some_and(|t| tied.contains(t))
        };
        let mut all = true;
        let mut least: Option<(u64, String, usize)> = None;
        let mut read = vec![];
        for fact in &f.facts {
            // What the system gave in a world that holds the row's givens.
            let fits = |w: &judgement::World| {
                fact.given.0.iter().all(|(g, args, v)| {
                    w.0.iter().any(|(h, at, u)| {
                        h == g && u == v && at.len() == args.len() && at.iter().zip(args).all(|(a, b)| b.as_ref().is_none_or(|b| a == b))
                    })
                })
            };
            let gave: Vec<&Gave> = self
                .system
                .iter()
                .filter(|s| whens.contains(&s.function) && by_tied(&s.by) && fits(&s.world))
                .collect();
            if gave.is_empty() {
                return None;
            }
            let mut library = (*self.library).clone();
            for (g, args, v) in &fact.given.0 {
                library = library.given_any(g, args.clone(), v.clone()).unwrap_or_else(|same| same);
            }
            for s in &gave {
                library = library.measured(&s.function, s.point.clone(), s.value.clone());
            }
            let exact = Exact {
                calls: Arc::new(library),
                log: crate::simulation::Log::kept(),
                run: Default::default(),
            };
            let (call, args) = call_at(path, &fact.takes);
            let result = eval(&exact, &args, &call);
            // Each call of a `when` the run made: one the system gave.
            let mut used = vec![];
            for (g, at) in exact.log.calls() {
                if !whens.contains(&g) {
                    continue;
                }
                let s = gave.iter().find(|s| s.function == g && s.point == at)?;
                used.push(*s);
            }
            if used.is_empty() {
                return None;
            }
            let truths = match result {
                Ok(Value::Truth(b)) => vec![b],
                Ok(Value::Record(_, vs)) => vs.iter().map(|v| matches!(v, Value::Truth(true))).collect(),
                _ => return None,
            };
            all &= truths.iter().all(|b| *b);
            for s in used {
                read.push((s.function.clone(), s.point.clone()));
                if least.as_ref().is_none_or(|(c, _, _)| s.count < *c) {
                    least = Some((s.count, s.by.clone(), s.measurement));
                }
            }
        }
        let (count, by, first) = least?;
        Some(Ran { value: all, count, by, first, read })
    }

    fn take(&mut self, prop: Prop, value: bool, count: u64, by: &str, source: Source) {
        let taking = Taking {
            prop,
            value,
            count,
            by: by.to_string(),
        };
        // Two measurements that say one thing, by one voice and count, are
        // one taking: judgement cannot tell them apart.
        if let (Some(Source::Measurement(j)), Source::Measurement(i)) =
            (self.sources.get(&taking), source)
        {
            if *j != i {
                let message = format!(
                    "it says `{}` is {}, as measurements::{j} does, by the same voice and count: read once, and blamed with measurements::{j}",
                    print::print_prop(&taking.prop),
                    taking.value
                );
                let at = Path::to(&["measurements", &i.to_string()]);
                self.finding(X008, &at, message);
            }
        }
        self.sources.entry(taking.clone()).or_insert(source);
        self.takings.push(taking);
    }

    /// How each promise, and each require that names one, stands on its
    /// pieces beside its link (the user's rule, 2026-12-23): with a review
    /// of it they give it; one of them false, it is false, and its review
    /// with it. From several lists, any gives it, so each must have one
    /// false.
    fn pieces(&mut self) {
        let index = self.index;
        let not = |p: Prop| Prop::Not(Box::new(p));
        for at in index.items.keys() {
            let lists: Vec<(String, Vec<Prop>)> = evidence::links(index, at)
                .into_iter()
                .filter_map(|list| {
                    let pre: Option<Vec<Prop>> = list.iter().map(|p| index.prop_at(p)).collect();
                    let names: Vec<String> = list.iter().map(|p| p.to_string()).collect();
                    pre.filter(|pre| !pre.is_empty()).map(|pre| (names.join(", "), pre))
                })
                .collect();
            if lists.is_empty() {
                continue;
            }
            let promise = Prop::Named(at.to_string());
            let mut broken = Vec::new();
            for (names, pre) in &lists {
                let with = format!("{at}, by its review with ({names})");
                self.forward.insert(Prop::Named(with.clone()));
                let premises = [vec![as_reviewed(at)], pre.clone()].concat();
                self.write(with, premises, promise.clone());
                let way = match lists.len() {
                    1 => promise.clone(),
                    _ => Prop::Named(format!("{at} from ({names})")),
                };
                for p in pre {
                    let falls = format!("{} false makes {} false", print::print_prop(p), print::print_prop(&way));
                    self.rising.push(Prop::Named(falls.clone()));
                    self.write(falls, vec![not(p.clone())], not(way.clone()));
                }
                broken.push(not(way));
            }
            if lists.len() > 1 {
                let falls = format!("every way to {at} false makes it false");
                self.rising.push(Prop::Named(falls.clone()));
                self.write(falls, broken, not(promise.clone()));
            }
            let refused = format!("{at}, by its review");
            self.forward.insert(Prop::Named(refused.clone()));
            self.write(refused, vec![not(as_reviewed(at))], not(promise.clone()));
            let doubted = format!("{at} false makes its review wrong");
            self.doubting.push(Prop::Named(doubted.clone()));
            self.write(doubted, vec![not(promise)], not(as_reviewed(at)));
        }
    }

    /// A rule `pre |- post`, by `name`, written once and taken by the
    /// checker.
    fn write(&mut self, name: String, pre: Vec<Prop>, post: Prop) {
        if self.rules.contains_key(&name) {
            return;
        }
        self.rules.insert(
            name.clone(),
            Definition {
                pre,
                post: vec![post],
            },
        );
        self.take(Prop::Named(name), true, 1, CHECK, Source::Written);
    }

    fn finding(&mut self, code: crate::catalogue::Code, at: &Path, message: String) {
        self.findings.push(Finding {
            code,
            at: at.clone(),
            message,
        });
    }

    /// Whether `e` gives `want` with `values`, the functions with no body
    /// it calls giving any value their claims allow (the user's C,
    /// 2026-12-23: a measurement is checked against the bodies and claims
    /// of the model, and never adds to them). With the claims it rests on.
    fn settled(&self, exact: &Exact, values: &BTreeMap<String, Value>, e: &Expression<Op>, want: &Value) -> (Option<bool>, Vec<Prop>) {
        use crate::agree::Gives;
        let (gives, claims) = crate::agree::settled(self.index, &exact.calls, self.agree, values, e, want);
        let on = claims.into_iter().map(Prop::Named).collect();
        match gives {
            Gives::Expected => (Some(true), on),
            Gives::Other => (Some(false), on),
            Gives::Either => (None, vec![]),
        }
    }

    /// X024: what `said` of a measurement needs of `g`, a function of a
    /// subject whose claims and facts leave it open.
    fn left_open(&mut self, at: &Path, said: &str, g: &str) {
        self.open.push(Hint {
            code: X024,
            at: at.clone(),
            message: format!("{said} is left open: the model does not settle what `{g}` gives there; a claim or a fact of `{g}` would"),
        });
    }

    /// Whether `by` measured `f`, a function of the world, on a stub: a
    /// test tied to one of an `evals` block that stubs its environment.
    fn on_stub(&self, f: &str, by: &str) -> bool {
        let Some((env, _)) = f.rsplit_once("::") else { return false };
        let test = by.strip_prefix("test:").and_then(|t| t.rsplit("::").next());
        self.model.ties.iter().filter(|t| t.at.path.last().map(String::as_str) == test).any(|t| {
            let [part, name] = t.item.names.as_slice() else { return false };
            self.model.parts.iter().filter(|p| &p.name == part).any(|p| p.worlds.iter().any(|(t, e, w)| t == name && e == env && *w == crate::model::World::Stub))
        })
    }

    /// Whether `g` is a function of the world, whose value a measurement
    /// can give as an input.
    fn of_world(&self, g: &str) -> bool {
        g.rsplit_once("::").is_some_and(|(p, _)| self.model.parts.iter().any(|q| q.name == p && q.kind == Kind::Environment))
    }

    /// The ties of these functions, each by its own tie or its part's.
    fn ties(&self, functions: &BTreeSet<String>) -> Vec<Prop> {
        let parts: BTreeSet<&str> = functions
            .iter()
            .filter_map(|f| f.rsplit_once("::").map(|(part, _)| part))
            .collect();
        self.model
            .ties
            .iter()
            .filter(|t| {
                let item = t.item.to_string();
                functions.contains(&item)
                    || (t.item.names.len() == 1 && parts.contains(item.as_str()))
            })
            .map(|t| t.prop())
            .collect::<BTreeSet<Prop>>()
            .into_iter()
            .collect()
    }

    /// The functions these expressions call, and those they call in
    /// turn, by path.
    fn reach<'e>(&self, from: impl IntoIterator<Item = &'e Expression<Op>>) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        let mut todo: Vec<&Expression<Op>> = from.into_iter().collect();
        while let Some(e) = todo.pop() {
            if let Expression::Apply(op, args) = e {
                if let Op::Call(f, _) = op {
                    if found.insert(f.clone()) {
                        if let Some(body) =
                            self.index.functions.get(f).and_then(|g| g.body.as_ref())
                        {
                            todo.push(body);
                        }
                    }
                }
                todo.extend(args.iter().map(|a| &a.body));
            }
        }
        found
    }

    /// One measurement: at each output, what the model expects there,
    /// and what the measurement then says.
    /// A measurement outside a range of `f` at `x`: a finding, and, when
    /// the system was seen to give it, a taking that `f` is not correct
    /// there, by its ties: a drift between the model and the code, unless
    /// the measurement was taken wrong.
    #[allow(clippy::too_many_arguments)]
    fn drift(
        &mut self,
        i: usize,
        m: &Measurement,
        at: &Path,
        f: &Path,
        x: &[Value],
        point: &str,
        drift: &str,
    ) {
        let message = match m.seen {
            true => format!("at {point}, {drift}: the system and the model disagree there, a drift between them or a measurement taken wrong"),
            false => format!("the test expected, at {point}, {drift}: the model says nothing there"),
        };
        self.finding(X011, at, message);
        if !m.seen {
            return;
        }
        let path = f.to_string();
        let prop = Prop::Correct {
            function: path.clone(),
            at: Term::Point(x.to_vec()),
        };
        self.take(prop.clone(), false, m.count, &m.by, Source::Measurement(i));
        let ties = self.ties(&BTreeSet::from([path.clone()]));
        self.write(
            format!("{path} at {point}, by its ties"),
            ties,
            prop.clone(),
        );
        self.written.push((f.clone(), prop));
    }

    /// The claims of each function the model's run of `path` at `x`
    /// called, and of the record each gave, read at the point it was
    /// called: each instance taken by `PATH`, for the test saw only the
    /// caller, and written from the claim, the run the test saw and the
    /// ties (finding 14). A point a test saw itself is left to it.
    #[allow(clippy::too_many_arguments)]
    fn ways(
        &mut self,
        i: usize,
        exact: &Exact,
        call: &Expression<Op>,
        args: &BTreeMap<String, Value>,
        (path, x): (&str, &[Value]),
        ran: &Prop,
        point: &str,
    ) {
        let logged = Exact {
            log: crate::simulation::Log::kept(),
            ..exact.clone()
        };
        let _ = eval(&logged, args, call);
        let mut seen = BTreeSet::new();
        for (g, at) in logged.log.bodies() {
            if (g.as_str() == path && at.as_slice() == x)
                || self.measured.contains(&(g.clone(), at.clone()))
                || !seen.insert((g.clone(), at.clone()))
            {
                continue;
            }
            let Some(function) = self.index.functions.get(g.as_str()).copied() else {
                continue;
            };
            let (gcall, gargs) = call_at(&g, &at);
            let Ok(gave) = eval(exact, &gargs, &gcall) else {
                continue;
            };
            let called = format!("{g}{}", print::values(&at));
            let way = format!(" on the way of {path} at {point}");
            let mut values: BTreeMap<String, Value> = function
                .takes
                .iter()
                .map(|(n, _)| n.clone())
                .zip(at.iter().cloned())
                .collect();
            values.insert(function.gives.0.clone(), gave.clone());
            let mut said: Vec<(String, String, Value)> = Vec::new();
            for c in &function.claims {
                if let Ok(Value::Truth(b)) = eval(exact, &values, &c.holds) {
                    let claim = format!("{g}::{}", c.name);
                    let instance = format!("{claim} at {}", print::values(&at));
                    said.push((claim, instance, Value::Truth(b)));
                }
            }
            let records = &self.index.records;
            for (claim, _, agreement) in crate::agree::record_claims(records, exact, &gave) {
                let b = match agreement {
                    crate::agree::Agreement::Holds => true,
                    crate::agree::Agreement::Fails { .. } => false,
                    _ => continue,
                };
                // A record claim's path: its part, the record, the claim.
                let Some((record, name)) = claim.rsplit_once("::") else {
                    continue;
                };
                let whole = format!("{record}::{}::{name}", crate::model::own(record));
                let instance = format!("{whole} of what {called} gave");
                said.push((whole, instance, Value::Truth(b)));
            }
            for (claim, instance, b) in said {
                let Value::Truth(b) = b else { continue };
                let instance = Prop::Named(format!("{instance}{way}"));
                self.held.entry(self.index.path_of(&claim)).or_default().push((b, i, PATH.to_string(), 1));
                self.take(instance.clone(), b, 1, PATH, Source::Path(i));
                let mut through = BTreeSet::from([g.clone(), path.to_string()]);
                through.extend(self.reach([call]));
                let pre = [
                    vec![ran.clone(), Prop::Named(claim.clone())],
                    self.ties(&through),
                ]
                .concat();
                let name = match instance {
                    Prop::Named(ref n) => format!("{n}, by its ties"),
                    _ => continue,
                };
                self.write(name, pre, instance.clone());
                self.written.push((self.index.path_of(&claim), instance));
            }
        }
    }

    /// A claim the model proves, each case of its function measured: the
    /// proof holds of the system as far as the code decides as the model,
    /// which those runs show (`PATH`), or the ties of the function and of
    /// what it calls once reviewed, given what it reads of the world.
    fn lent(&mut self, c: &crate::columns::Column, world: &BTreeSet<Prop>) {
        let Some((_, owner)) = c.at.names.split_last() else { return };
        let owner = owner.join("::");
        let mut through = self.reach(self.index.functions.get(&owner).and_then(|f| f.body.as_ref()));
        let of_world: Vec<Prop> = world
            .iter()
            .filter(|p| matches!(p, Prop::Named(n) if through.iter().any(|f| n.strip_prefix(f.as_str()).is_some_and(|r| r.starts_with("::")))))
            .cloned()
            .collect();
        // An item a review says is not the function decides nothing.
        let denied = denied(&self.takings);
        if self.model.ties.iter().any(|t| {
            let item = t.item.to_string();
            (item == owner || through.contains(&item)) && denied.contains(&t.prop())
        }) {
            return;
        }
        let whole = Prop::Named(c.at.to_string());
        let way = as_the_model(&c.at);
        self.take(way.clone(), true, 1, PATH, Source::Lent);
        self.write(format!("{}, as proved in the model", c.at), [vec![way], of_world.clone()].concat(), whole.clone());
        if !self.model.ties.iter().any(|t| t.item.to_string() == owner) {
            return;
        }
        // Compiled with all it reaches, the proof is of the code as it is
        // (`carried`): its cases say nothing more of it.
        if c.compiled && self.through(&owner).is_some_and(|t| t.written.is_empty()) {
            return;
        }
        through.insert(owner);
        let pre = [c.runs.clone(), self.ties(&through), of_world].concat();
        self.write(format!("{}, each case measured, by its ties", c.at), pre, whole);
    }

    /// The functions Mitra compiled with every function of ours they
    /// reach: those with a body compiled too, the others tied. What the
    /// model proves of one, the code written keeps, if the compiler is
    /// right and those others are as the model says.
    fn whole(&self) -> BTreeMap<String, Through> {
        self.compiled.keys().filter_map(|f| Some((f.clone(), self.through(f)?))).collect()
    }

    fn through(&self, owner: &str) -> Option<Through> {
        let mut all = self.reach(self.index.functions.get(owner).and_then(|f| f.body.as_ref()));
        all.insert(owner.to_string());
        let mut out = Through::default();
        for f in all {
            let part = f.rsplit_once("::").and_then(|(p, _)| self.model.parts.iter().find(|q| q.name == p))?;
            // std is Mitra's own, built with what it compiles; what the
            // world does is assumed, by its claims.
            if part.file.as_deref().is_some_and(|f| f.starts_with("std/")) || self.of_world(&f) {
                continue;
            }
            let function = self.index.functions.get(&f)?;
            let generic = crate::generic::generic_of(&self.index.path_of(&f)).map_or(f.clone(), |g| g.to_string());
            match &function.body {
                Some(_) => {
                    self.compiled.get(&generic)?;
                    out.compiled.insert(generic);
                }
                None => {
                    if self.ties(&BTreeSet::from([f.clone()])).is_empty() {
                        return None;
                    }
                    let at = self.index.path_of(&f);
                    out.claims.extend(function.claims.iter().map(|c| at.then(&c.name)));
                    out.written.insert(f);
                }
            }
        }
        Some(out)
    }

    /// A claim the model proves of a function Mitra compiled: it holds of
    /// the code, for every input, as far as the compiler is right, given
    /// what the model says of the code it reaches that Mitra did not
    /// compile, and of the world.
    fn carried(&mut self, c: &crate::columns::Column, world: &BTreeSet<Prop>, carried: &mut BTreeMap<Prop, Through>) {
        let Some((_, owner)) = c.at.names.split_last() else { return };
        let owner = owner.join("::");
        let Some(through) = self.through(&owner) else { return };
        let denied = denied(&self.takings);
        let compiled: Vec<Prop> = through.compiled.iter().filter_map(|f| self.compiled.get(f)).flatten().cloned().collect();
        let ties = [compiled, self.ties(&through.written)].concat();
        if ties.iter().any(|t| denied.contains(t)) {
            return;
        }
        let reached = self.reach(self.index.functions.get(&owner).and_then(|f| f.body.as_ref()));
        let of_world = world
            .iter()
            .filter(|p| matches!(p, Prop::Named(n) if reached.iter().any(|f| n.strip_prefix(f.as_str()).is_some_and(|r| r.starts_with("::")))))
            .cloned();
        let claims = through.claims.iter().filter_map(|c| self.index.prop_at(c));
        let pre: BTreeSet<Prop> = ties.into_iter().chain(claims).chain(of_world).collect();
        let whole = Prop::Named(c.at.to_string());
        self.write(format!("{}, proved in the model, its code compiled", c.at), pre.into_iter().collect(), whole.clone());
        carried.insert(whole, through);
    }

    /// Each claim the system was measured to hold, and at no point to
    /// break: held by the first test that saw it, its runs counted. Runs
    /// of an item a review says is not the function show nothing of it.
    fn claims_held(&mut self, ledger: &Ledger) {
        let denied = denied(&self.takings);
        for (claim, seen) in std::mem::take(&mut self.held) {
            let Some(prop) = self.index.prop_at(&claim) else { continue };
            let owner = claim.names[..claim.names.len().saturating_sub(1)].join("::");
            if self.model.ties.iter().any(|t| t.item.to_string() == owner && denied.contains(&t.prop())) {
                continue;
            }
            // What a test saw itself, before what it saw through a caller.
            let first = seen.iter().find(|(_, _, by, _)| by != PATH).or(seen.first());
            let Some((_, i, by, _)) = first.filter(|_| seen.iter().all(|(value, ..)| *value)).cloned() else { continue };
            let count = seen.iter().filter(|(_, _, b, _)| *b == by).fold(0u64, |n, (.., c)| n.saturating_add(*c));
            let source = if by == PATH { Source::Path(i) } else { Source::Measurement(i) };
            // A run that went through it saw it as the run it is.
            let who = |(_, i, by, _): &(bool, usize, String, u64)| match ledger.measurements.get(*i) {
                Some(m) if by == PATH => m.by.clone(),
                _ => by.clone(),
            };
            self.seen_by.insert(prop.clone(), seen.iter().map(who).collect());
            self.take(prop, true, count, &by, source);
        }
    }

    /// Each tie of a function a run of the system was seen to agree with
    /// the model at, and at no point to disagree: held by the first such
    /// run, those of its voice counted. No run of an item a review says is
    /// not the function holds it.
    fn ties_held(&mut self) {
        let denied = denied(&self.takings);
        for tie in &self.model.ties {
            let item = tie.item.to_string();
            let of = |t: &&Taking| matches!(&t.prop, Prop::Correct { function, .. } if *function == item);
            if denied.contains(&tie.prop()) || self.takings.iter().filter(of).any(|t| !t.value) {
                continue;
            }
            let ran = |t: &Taking| match self.sources.get(t) {
                Some(Source::Measurement(i)) => Some((*i, t.by.clone(), t.count)),
                _ => None,
            };
            let runs: Vec<(usize, String, u64)> = self.takings.iter().filter(of).filter_map(ran).collect();
            let Some((i, by, _)) = runs.iter().min().cloned() else { continue };
            let count = runs.iter().filter(|(_, b, _)| *b == by).fold(0u64, |n, (.., c)| n.saturating_add(*c));
            self.take(tie.prop(), true, count, &by, Source::Measurement(i));
        }
    }

    /// Each value the measurement gives or saw, against the claims of
    /// each record in it (finding 10b): a value the model says no one
    /// makes is said, never read as if it were one, by who gave it.
    fn record_claims(&mut self, m: &Measurement, at: &Path) {
        let exact = Exact {
            calls: Arc::new(self.library.clone()),
            log: Default::default(),
            run: Default::default(),
        };
        let index = self.index;
        let sides = m
            .inputs
            .iter()
            .map(|p| (p, true))
            .chain(m.outputs.iter().map(|p| (p, false)));
        for ((p, v), input) in sides {
            let world = port(index, p).is_some_and(|q| q.gives && q.function.body.is_none());
            let who = match (input, world, m.seen) {
                (true, true, _) => "the world gave",
                (true, false, _) => "the test gave",
                (false, _, true) => "the system gave",
                (false, _, false) => "the test expected",
            };
            let why = match (input, world) {
                (true, true) => "the environment, or the claim, is wrong",
                (true, false) => "the test, or the claim, is wrong",
                (false, _) => "a drift between the model and the code, or the claim is wrong",
            };
            for (claim, w, agreement) in crate::agree::record_claims(&index.records, &exact, v) {
                let message = match agreement {
                    crate::agree::Agreement::Fails { .. } => format!(
                        "{who} `{p}` holding {}, which breaks record claim `{claim}`: {why}",
                        print::value(&w)
                    ),
                    crate::agree::Agreement::Unknown { why } => format!(
                        "{who} `{p}` holding {}: record claim `{claim}` is not decided there, {why}",
                        print::value(&w)
                    ),
                    crate::agree::Agreement::Endless { fault, .. } => format!(
                        "{who} `{p}` holding {}: record claim `{claim}` is not decided there, {}",
                        print::value(&w),
                        fault.endless(None).unwrap_or_default()
                    ),
                    _ => continue,
                };
                self.finding(X014, at, message);
            }
        }
    }

    fn measurement(&mut self, i: usize, m: &Measurement) {
        let at = Path::to(&["measurements", &i.to_string()]);
        let index = self.index;
        let given: BTreeMap<&Path, &Value> = m.inputs.iter().map(|(p, v)| (p, v)).collect();
        let args_of = |f: &Path, function: &Function| -> Option<Vec<Value>> {
            let args = function
                .takes
                .iter()
                .map(|(n, _)| given.get(&f.then(n)).map(|v| (*v).clone()));
            args.collect()
        };
        self.record_claims(m, &at);
        // What a function with no body gave, at its point: read before
        // its facts.
        let mut library = self.library.clone();
        let mut rows: BTreeMap<String, &Path> = BTreeMap::new();
        for (p, v) in &m.inputs {
            let Some(port) = port(index, p) else { continue };
            if !port.gives || port.function.body.is_some() {
                continue;
            }
            let path = port.at.to_string();
            if let Some(args) = args_of(&port.at, port.function) {
                // A value outside its range: the system gave what the
                // model says it never gives.
                if let Some(drift) = outside(port.function, &args, v) {
                    let point = print::values(&args);
                    self.drift(i, m, &at, &port.at, &args, &point, &drift);
                    continue;
                }
                // Refused only for a value of another type, which V003
                // refuses before.
                library = library
                    .given(&path, args, v.clone())
                    .unwrap_or_else(|same| same);
                rows.insert(path, p);
            }
        }
        // What a function the run called at several arguments gave, a
        // row a call, read by its arguments as a `given` is.
        for (g, args, v) in &m.world.0 {
            let Some(function) = index.functions.get(g.as_str()) else { continue };
            let f = Path::to(&g.split("::").collect::<Vec<_>>());
            if let Some(drift) = outside(function, args, v) {
                let point = print::values(args);
                self.drift(i, m, &at, &f, args, &point, &drift);
                continue;
            }
            library = library.given(g, args.clone(), v.clone()).unwrap_or_else(|same| same);
        }
        let exact = Exact {
            calls: Arc::new(library),
            log: Default::default(),
            run: Default::default(),
        };
        let mut read: BTreeSet<&Path> = BTreeSet::new();
        let mut read_rows: BTreeSet<&str> = BTreeSet::new();
        for (o, y) in &m.outputs {
            let Some(port) = port(index, o) else { continue };
            let f = port.at.clone();
            let path = f.to_string();
            let function = port.function;
            let Some(x) = args_of(&f, function) else {
                continue;
            };
            let point = print::values(&x);
            // Outside a range: the system and the model's range disagree.
            if let Some(drift) = outside(function, &x, y) {
                for (p, _) in &m.inputs {
                    if p.names.len() == 3 && format!("{}::{}", p.names[0], p.names[1]) == path {
                        read.insert(p);
                    }
                }
                self.drift(i, m, &at, &f, &x, &point, &drift);
                continue;
            }
            // What it reads: its arguments, and what the functions its
            // body and claims call gave.
            let claims = function.claims.iter().map(|c| &c.holds);
            let reached = self.reach(function.body.iter().chain(claims));
            for (p, _) in &m.inputs {
                let [part, g, _] = p.names.as_slice() else {
                    continue;
                };
                let g = format!("{part}::{g}");
                // Its own arguments, and what a function it reaches gave,
                // with that function's arguments, read as its row.
                if g == path || (reached.contains(&g) && rows.contains_key(&g)) {
                    read.insert(p);
                }
            }
            // The world the run read: what each function with no body it
            // reaches gave, in the point it is judged at (finding 16).
            let mut world = judgement::World::default();
            for (g, p) in &rows {
                if !reached.contains(g) || g == &path {
                    continue;
                }
                let Some(row) = self::port(index, p) else {
                    continue;
                };
                if let (Some(args), Some(v)) = (args_of(&row.at, row.function), given.get(p)) {
                    world.0.push((g.clone(), args, (*v).clone()));
                }
            }
            for (g, args, v) in &m.world.0 {
                if reached.contains(g) && g != &path {
                    read_rows.insert(g);
                    world.0.push((g.clone(), args.clone(), v.clone()));
                }
            }
            let at_point = match world.0.is_empty() {
                true => Term::Point(x.clone()),
                false => Term::Given {
                    point: x.clone(),
                    world: world.clone(),
                },
            };
            let point = format!("{point}{}", print::world(&world));
            // What the model expects: the value it computes.
            let (call, args) = call_at(&path, &x);
            let expected = eval(&exact, &args, &call);
            // The way the model's run took through the function's own
            // `if`s and `match`es: the case of it this run measured.
            // Of a check that failed too: the system did not do there what
            // the model does.
            let way = match function.body.is_some() {
                true => {
                    let logged = Exact {
                        log: crate::simulation::Log::kept(),
                        ..exact.clone()
                    };
                    let _ = eval(&logged, &args, &call);
                    Some(logged.log.own_path())
                }
                false => None,
            };
            let shown = |v: &Value| format!("`{o} = {}`", print::value(v));
            let mut correct: Option<bool> = None;
            let mut opaque = false;
            // The claims of functions with no body the value rests on.
            let mut on: Vec<Prop> = vec![];
            match &expected {
                Ok(v) if matches(v, y).is_err() => {
                    let g = matches(v, y).unwrap_err();
                    let message = format!(
                        "at {point}, {} is known in part: only `{g}`, not known, could tell it from what the model gives, {}",
                        shown(y),
                        print::value(v)
                    );
                    self.finding(X010, &at, message);
                }
                Ok(v) if m.seen => correct = Some(matches(v, y) == Ok(true)),
                Ok(v) if matches(v, y) == Ok(true) => correct = Some(false),
                Ok(v) => {
                    let message = format!(
                        "the test expected {} at {point}, the model gives {}: the system did not give the first, and whether it gave the second is not known",
                        shown(y),
                        print::value(v)
                    );
                    self.finding(X002, &at, message);
                }
                Err(Fault::Op(Undefined::Unknown(g))) if g == &path => opaque = true,
                Err(Fault::Op(Undefined::Unknown(g)))
                    if !self.index.functions.contains_key(g.as_str()) =>
                {
                    let message = format!(
                        "at {point}, `{path}` reads `{g}`, which this measurement does not know"
                    );
                    self.finding(X010, &at, message);
                }
                Err(Fault::Op(Undefined::Budget(why))) => {
                    self.finding(X009, &at, format!("at {point}, `{path}`: {why}"));
                }
                Err(Fault::Op(e @ Undefined::EndlessRepeat { .. })) => {
                    let why = e.endless(Some(&path.to_string())).unwrap_or_default();
                    self.finding(X016, &at, format!("at {point}, `{path}`: {why}"));
                }
                Err(Fault::Op(Undefined::Unknown(g))) => {
                    if m.seen {
                        (correct, on) = self.settled(&exact, &args, &call, y);
                    }
                    if correct.is_none() && m.seen && !self.of_world(g) {
                        self.left_open(&at, &format!("what `{path}` gave at {point}"), g);
                    }
                    let message = format!(
                        "at {point}, `{path}` needs what `{g}` gave, which nothing gives: measure it as an input"
                    );
                    if correct.is_none() && (!m.seen || self.of_world(g)) {
                        self.finding(X004, &at, message);
                    }
                }
                // The model gives no value there.
                Err(_) if m.seen => correct = Some(false),
                Err(_) => {
                    let message = format!(
                        "the test expected {} at {point}, and the model gives no value there",
                        shown(y)
                    );
                    self.finding(X002, &at, message);
                }
            }
            if m.seen {
                self.system.push(Gave {
                    function: path.clone(),
                    point: x.clone(),
                    world: world.clone(),
                    value: y.clone(),
                    measurement: i,
                    by: m.by.clone(),
                    count: m.count,
                });
            }
            // Each call the system made, as `then` lists it: one the
            // model's run does not make is against it (BDD step 2).
            if m.seen && !m.effects.0.is_empty() {
                let logged = Exact {
                    log: crate::simulation::Log::kept(),
                    ..exact.clone()
                };
                let _ = eval(&logged, &args, &call);
                let made = logged.log.calls();
                for (g, want) in &m.effects.0 {
                    let fits = |(h, at): &(String, Vec<Value>)| {
                        h == g
                            && at.len() == want.len()
                            && at
                                .iter()
                                .zip(want)
                                .all(|(v, a)| a.as_ref().is_none_or(|a| a == v))
                    };
                    if !made.iter().any(fits) {
                        correct = Some(false);
                    }
                }
            }
            // Each claim, read with what the system gave.
            let mut held = Vec::new();
            let mut undecided = false;
            if m.seen {
                let mut values: BTreeMap<String, Value> = function
                    .takes
                    .iter()
                    .map(|(n, _)| n.clone())
                    .zip(x.iter().cloned())
                    .collect();
                values.insert(function.gives.0.clone(), y.clone());
                for c in &function.claims {
                    // An `all` read at the values the row holds.
                    let mut at_row = values.clone();
                    let holds = crate::agree::drawn_at_row(&c.holds, &mut at_row, &exact, self.points)
                        .unwrap_or_else(|| c.holds.clone());
                    match eval(&exact, &at_row, &holds) {
                        Ok(Value::Truth(b)) => held.push((c, b, vec![])),
                        Err(Fault::Op(Undefined::Unknown(g)))
                            if !self.index.functions.contains_key(g.as_str()) =>
                        {
                            undecided = true;
                            let message = format!(
                                "claim `{}` at {point}: it reads `{g}`, which this measurement does not know",
                                c.name
                            );
                            self.finding(X010, &at, message);
                        }
                        Err(Fault::Op(Undefined::Unknown(g))) => {
                            if let (Some(b), on) = self.settled(&exact, &at_row, &holds, &Value::Truth(true)) {
                                held.push((c, b, on));
                                continue;
                            }
                            undecided = true;
                            if !self.of_world(&g) {
                                self.left_open(&at, &format!("claim `{}` at {point}", c.name), &g);
                                continue;
                            }
                            let message = format!(
                                "claim `{}` at {point}: it needs what `{g}` gave, which nothing gives",
                                c.name
                            );
                            self.finding(X003, &at, message);
                        }
                        Err(Fault::Op(Undefined::Budget(why))) => {
                            undecided = true;
                            let message = format!("claim `{}` at {point}: {why}", c.name);
                            self.finding(X009, &at, message);
                        }
                        Err(Fault::Op(e @ Undefined::EndlessRepeat { .. })) => {
                            undecided = true;
                            let why = e.endless(Some(&path.to_string())).unwrap_or_default();
                            let message = format!("claim `{}` at {point}: {why}", c.name);
                            self.finding(X016, &at, message);
                        }
                        _ => {
                            undecided = true;
                            let message =
                                format!("claim `{}` at {point}: it gives no truth there", c.name);
                            self.finding(X003, &at, message);
                        }
                    }
                }
            }
            // With no value to compare, the claims decide: false when one
            // is, true when all are.
            if opaque && !held.is_empty() {
                if held.iter().any(|(_, b, _)| !b) {
                    correct = Some(false);
                } else if !undecided {
                    correct = Some(true);
                }
            }
            if opaque && !function.claims.is_empty() && !m.seen {
                let message = format!(
                    "the test expected {} at {point}, and the system gave something else: nothing in the model says what `{path}` gives there, and its claims need what it gave",
                    shown(y)
                );
                self.finding(X002, &at, message);
            }
            if opaque && function.claims.is_empty() {
                match m.seen {
                    true => self
                        .observed
                        .entry((f.clone(), x.clone()))
                        .or_default()
                        .push((i, y.clone())),
                    false => {
                        let message = format!(
                            "the test expected {} at {point}, and nothing in the model says what `{path}` gives there",
                            shown(y)
                        );
                        self.finding(X002, &at, message);
                    }
                }
            }
            // Through what the model's value came: the body and what it
            // calls, or, with no value, the claims that decided.
            let mut through = match opaque {
                true => self.reach(function.claims.iter().map(|c| &c.holds)),
                false => self.reach(function.body.iter()),
            };
            through.insert(path.clone());
            let ties = self.ties(&through);
            // What the run gave there, as the test saw it: a premise of
            // each rule written from it, so that what the rule gives
            // weighs what the test weighs, and the checker's weight
            // stays its own (finding 18). Every run at the point says it: a
            // rule is written once a point, and rests on any one of them.
            // Two runs one voice saw give two things would be one taking:
            // the second says so by its place, with rules of its own.
            let gave = |at: &str| Prop::Named(format!("a run gave {path} at {point}{at}"));
            let run = |ran: &Prop| Taking { prop: ran.clone(), value: true, count: m.count, by: m.by.clone() };
            let own = match self.sources.contains_key(&run(&gave(""))) {
                true => format!(" ({at})"),
                false => String::new(),
            };
            let ran = gave(&own);
            if correct.is_some() || !held.is_empty() {
                self.take(ran.clone(), true, m.count, &m.by, Source::Measurement(i));
            }
            let ties = [vec![ran.clone()], ties, on].concat();
            // Read once the calls the run made are: one the model does not
            // make is against it.
            if let (Some(way), Some(agrees)) = (way, correct) {
                self.ways.push(crate::columns::Way {
                    function: path.clone(),
                    way,
                    agrees,
                    ran: ran.clone(),
                });
            }
            if let Some(value) = correct {
                let prop = Prop::Correct {
                    function: path.clone(),
                    at: at_point.clone(),
                };
                self.take(prop.clone(), value, m.count, &m.by, Source::Measurement(i));
                self.write(
                    format!("{path} at {point}, by its ties{own}"),
                    ties.clone(),
                    prop.clone(),
                );
                self.written.push((f.clone(), prop));
            }
            for (c, value, on) in held {
                let claim = f.then(&c.name);
                let instance = Prop::Named(format!("{claim} at {point}"));
                // A run on a stub says what the stub answers, nothing of the
                // world it plays.
                if !value || !self.on_stub(&path, &m.by) {
                    self.held.entry(claim.clone()).or_default().push((value, i, m.by.clone(), m.count));
                }
                self.take(
                    instance.clone(),
                    value,
                    m.count,
                    &m.by,
                    Source::Measurement(i),
                );
                let mut through = self.reach([&c.holds]);
                through.insert(path.clone());
                let pre = [
                    vec![ran.clone(), Prop::Named(claim.to_string())],
                    self.ties(&through),
                    on,
                ]
                .concat();
                self.write(
                    format!("{claim} at {point}, by its ties{own}"),
                    pre,
                    instance.clone(),
                );
                self.written.push((claim, instance));
            }
            // The functions its run went through, as the model runs it:
            // the claims of each, at the point it was called (finding
            // 14). Only where the system gave what the model gives.
            if m.seen && correct == Some(true) {
                self.ways(i, &exact, &call, &args, (&path, &x), &ran, &point);
            }
        }
        for (p, _) in &m.inputs {
            if !read.contains(p) {
                let message =
                    format!("`{p}` is given, and nothing this measurement measures reads it");
                self.finding(X005, &at, message);
            }
        }
        for (g, args, v) in &m.world.0 {
            if !read_rows.contains(g.as_str()) {
                let message = format!(
                    "`{g}{} -> {}` is given, and nothing this measurement measures reads it",
                    print::values(args),
                    print::value(v)
                );
                self.finding(X005, &at, message);
            }
        }
    }
}

/// What opaque functions gave where nothing said what they should: each
/// a finding, and a hint to copy them as facts when a subject's
/// function gave one value at each point.
fn observations(model: &Model, observed: Observed, findings: &mut Vec<Finding>) -> Vec<Hint> {
    let mut by_function: BTreeMap<Path, Vec<Seen>> = BTreeMap::new();
    for ((f, x), seen) in observed {
        for (i, y) in &seen {
            findings.push(Finding {
                code: X001,
                at: Path::to(&["measurements", &i.to_string()]),
                message: format!(
                    "`{f}` gave {} at {}: nothing in the model says what it should give there, and nothing measured reads it",
                    print::value(y),
                    print::values(&x)
                ),
            });
        }
        let values = seen.into_iter().map(|(_, y)| y).collect();
        by_function.entry(f).or_default().push((x, values));
    }
    let mut hints = Vec::new();
    for (f, points) in by_function {
        let subject = model
            .parts
            .iter()
            .any(|p| p.name == f.names[0] && p.kind == Kind::Subject);
        let steady = points
            .iter()
            .all(|(_, ys)| ys.windows(2).all(|w| w[0] == w[1]));
        if subject && steady {
            let rows: Vec<String> = points
                .iter()
                .map(|(x, ys)| print::print_row(x, &ys[0]))
                .collect();
            hints.push(Hint {
                code: X007,
                at: f.clone(),
                message: format!(
                    "`{f}` gave one value at each point measured: copy them as facts? `{}`",
                    rows.iter().map(|r| format!("fact {r};")).collect::<Vec<_>>().join(" ")
                ),
            });
        }
    }
    hints
}

/// Judgement at work: an opinion of each proposition, joined as rules
/// give more. A negation is kept with what it negates: an opinion of
/// `!p` is one of `p`, its sides swapped, so that `p` and `!p` meet.
/// The first point of the set of an all or an any, listed as `cases`
/// lists it, whose condition was not read to its end.
fn undecided(q: &Prop, settings: &Settings) -> Option<Vec<Value>> {
    let (Prop::All { over, .. } | Prop::Any { over, .. }) = q else {
        return None;
    };
    let mut size = num_bigint::BigInt::from(1);
    for (_, lo, hi) in &over.ranges {
        let (Value::Int(lo), Value::Int(hi)) = (lo, hi) else {
            return None;
        };
        size *= (hi - lo).max(num_bigint::BigInt::from(0));
    }
    if size > num_bigint::BigInt::from(settings.cases) {
        return None;
    }
    over.undecided()
}

/// An all or an any whose set is listed, few enough points in its
/// ranges, and no point is in it: its condition false at each (X013).
fn none_in(q: &Prop, settings: &Settings) -> bool {
    let (Prop::All { over, .. } | Prop::Any { over, .. }) = q else {
        return false;
    };
    let mut size = num_bigint::BigInt::from(1);
    for (_, lo, hi) in &over.ranges {
        let (Value::Int(lo), Value::Int(hi)) = (lo, hi) else {
            return false;
        };
        size *= (hi - lo).max(num_bigint::BigInt::from(0));
    }
    size <= num_bigint::BigInt::from(settings.cases)
        && over
            .points()
            .is_some_and(|mut points| points.next().is_none())
}

struct Judge {
    judgement: Judgement,
    opinions: BTreeMap<Prop, Opinion>,
    /// What follows true from more, or false from more, since the rules
    /// last read it.
    changed: Changed,
    /// The rules left out: their premises rest on too many sets.
    stopped: BTreeSet<Prop>,
    /// The rules read back only.
    answered: BTreeSet<Prop>,
    /// Each taking a proof by cases read at a point, with the others
    /// that say the same there.
    alike: BTreeMap<Taking, Vec<Taking>>,
}

/// What lies outside a range of `f`, called with `x` and giving `y`:
/// each such value with its range, or `None`.
fn outside(f: &Function, x: &[Value], y: &Value) -> Option<String> {
    let mut said = Vec::new();
    for ((n, _), v) in f.takes.iter().zip(x) {
        if let Some(range) = f.ranges.takes.get(n).filter(|r| !r.holds(v)) {
            said.push(format!(
                "`{n}` = {} lies outside its range {range}",
                print::value(v)
            ));
        }
    }
    if let Some((q, range)) = f.ranges.gives.as_ref().filter(|(_, r)| !r.holds(y)) {
        said.push(format!(
            "`{q}` = {} lies outside its range {range}",
            print::value(y)
        ));
    }
    match said.is_empty() {
        true => None,
        false => Some(said.join(", and ")),
    }
}

/// What `p` is kept under: what it negates, however many times.
fn kept(p: &Prop) -> &Prop {
    match p {
        Prop::Not(x) => kept(x),
        _ => p,
    }
}

/// Whether `p` negates what it is kept under: an odd number of `!`.
fn negated(p: &Prop) -> bool {
    match p {
        Prop::Not(x) => !negated(x),
        _ => false,
    }
}

/// What changed, by side: the propositions that follow true from more
/// sets, and those that follow false from more.
#[derive(Default)]
struct Changed {
    for_: BTreeSet<Prop>,
    against: BTreeSet<Prop>,
}

impl Changed {
    fn is_empty(&self) -> bool {
        self.for_.is_empty() && self.against.is_empty()
    }
    /// `p` follows true from more: of `!p`, `p` false from more.
    fn true_of(&self, p: &Prop) -> bool {
        match negated(p) {
            false => self.for_.contains(kept(p)),
            true => self.against.contains(kept(p)),
        }
    }
    fn false_of(&self, p: &Prop) -> bool {
        match negated(p) {
            false => self.against.contains(kept(p)),
            true => self.for_.contains(kept(p)),
        }
    }
    fn either(&self, p: &Prop) -> bool {
        self.for_.contains(kept(p)) || self.against.contains(kept(p))
    }
}

impl Judge {
    /// What `op` gives on these values, `None` when it does not apply.
    fn apply(&self, op: judgement::Op, args: Vec<judgement::Value>) -> Option<Opinion> {
        let names: Vec<String> = (0..args.len()).map(|i| format!("a{i}")).collect();
        let e = Expression::Apply(
            op,
            names
                .iter()
                .map(|n| Arg {
                    binds: vec![],
                    body: Expression::Name(n.clone()),
                })
                .collect(),
        );
        let values: BTreeMap<String, judgement::Value> = names.into_iter().zip(args).collect();
        match eval(&self.judgement, &values, &e) {
            Ok(judgement::Value::Opinion(o)) => Some(o),
            _ => None,
        }
    }

    /// `!o`, by judgement's `not`.
    fn not(&self, o: Opinion) -> Option<Opinion> {
        self.apply(judgement::Op::Not, vec![judgement::Value::Opinion(o)])
    }

    /// What is known of `p`: of `!p`, what is known of `p`, its sides
    /// swapped.
    fn opinion(&self, p: &Prop) -> Option<Opinion> {
        match p {
            Prop::Not(x) => self.not(self.opinion(x)?),
            _ => self.opinions.get(p).cloned(),
        }
    }

    /// Join `o` into what is known of its proposition: whether it adds.
    fn add(&mut self, mut o: Opinion) -> bool {
        while let Prop::Not(_) = o.about() {
            match self.not(o.clone()) {
                Some(n) => o = n,
                None => return false,
            }
        }
        let about = o.about().clone();
        let (joined, more_for, more_against) = match self.opinions.get(&about) {
            None => {
                let sides = (!o.rests_for().is_empty(), !o.rests_against().is_empty());
                (o, sides.0, sides.1)
            }
            Some(old) => {
                let both = vec![
                    judgement::Value::Opinion(old.clone()),
                    judgement::Value::Opinion(o),
                ];
                match self.apply(judgement::Op::Join, both) {
                    Some(j) if &j != old => {
                        let more_for = j.rests_for() != old.rests_for();
                        let more_against = j.rests_against() != old.rests_against();
                        (j, more_for, more_against)
                    }
                    _ => return false,
                }
            }
        };
        self.opinions.insert(about.clone(), joined);
        if more_for {
            self.changed.for_.insert(about.clone());
        }
        if more_against {
            self.changed.against.insert(about);
        }
        true
    }

    /// The opinion of `p`, when it follows true from something.
    fn told_true(&self, p: &Prop) -> Option<judgement::Value> {
        let o = self.opinion(p).filter(|o| !o.rests_for().is_empty())?;
        Some(judgement::Value::Opinion(o))
    }

    /// Every rule, forward and back, and every all and any by the
    /// points opinions are about, until nothing changes: whether it got
    /// there within the rounds. A rule is read again only when the side
    /// it reads of something changed: forward, its premises true; back,
    /// a post false, or the other premises true. What a round gives is
    /// joined at its end, so every rule of a round reads what the round
    /// began with: one link of a chain a round. Those of `one_way` are
    /// read forward only.
    fn run(&mut self, rules: &[Prop], quantified: &[Prop], one_way: &BTreeSet<Prop>, settings: &Settings) -> bool {
        for round in 0..settings.rounds {
            let changed = std::mem::take(&mut self.changed);
            if changed.is_empty() && round > 0 {
                return true;
            }
            let first = round == 0;
            let mut gave: Vec<Opinion> = Vec::new();
            for t in rules {
                let (Some(premises), Some(posts)) = (
                    self.judgement.premises(t),
                    self.judgement.posts(t).map(<[Prop]>::to_vec),
                ) else {
                    continue;
                };
                let premises_more = first || premises.iter().any(|p| changed.true_of(p));
                if !premises_more && !posts.iter().any(|q| changed.false_of(q)) {
                    continue;
                }
                // Forward: from every premise, each post.
                let all: Option<Vec<_>> = match premises_more && !self.answered.contains(t) {
                    true => premises.iter().map(|p| self.told_true(p)).collect(),
                    false => None,
                };
                if let Some(all) = all {
                    let sides: Vec<&Rests> = all
                        .iter()
                        .filter_map(|v| match v {
                            judgement::Value::Opinion(o) => Some(o.rests_for()),
                            _ => None,
                        })
                        .collect();
                    if !judgement::ways_within(&sides, settings.rests) {
                        self.stopped.insert(t.clone());
                    } else {
                        for post in 0..posts.len() {
                            let op = judgement::Op::Ponens { t: t.clone(), post };
                            gave.extend(self.apply(op, all.clone()));
                        }
                    }
                }
                // Back: from a post false and every premise but one, that
                // one is false.
                if one_way.contains(t) {
                    continue;
                }
                for (post, q) in posts.iter().enumerate() {
                    if !premises_more && !changed.false_of(q) {
                        continue;
                    }
                    let Some(false_q) = self.opinion(q).filter(|o| !o.rests_against().is_empty())
                    else {
                        continue;
                    };
                    for blame in 0..premises.len() {
                        let others: Option<Vec<_>> = premises
                            .iter()
                            .enumerate()
                            .filter(|(k, _)| *k != blame)
                            .map(|(_, p)| self.told_true(p))
                            .collect();
                        let Some(others) = others else { continue };
                        let sides: Vec<&Rests> = std::iter::once(false_q.rests_against())
                            .chain(others.iter().filter_map(|v| match v {
                                judgement::Value::Opinion(o) => Some(o.rests_for()),
                                _ => None,
                            }))
                            .collect();
                        if !judgement::ways_within(&sides, settings.rests) {
                            self.stopped.insert(t.clone());
                            continue;
                        }
                        let args =
                            [vec![judgement::Value::Opinion(false_q.clone())], others].concat();
                        let op = judgement::Op::Tollens {
                            t: t.clone(),
                            post,
                            blame,
                        };
                        gave.extend(self.apply(op, args));
                    }
                }
            }
            for o in gave {
                self.add(o);
            }
            for q in quantified {
                self.points(q, round == 0, &changed);
            }
        }
        self.changed.is_empty()
    }

    /// An all or an any at the points opinions are about: down to each
    /// (an instance), and up from each (a witness: an all false, an any
    /// true). Only where something changed, after the first round.
    fn points(&mut self, q: &Prop, first: bool, changed: &Changed) {
        // A point, or a point in a world (finding 16): an instance and a
        // witness read both, a proof by cases only the first.
        let written = |p: &Prop| match p {
            Prop::Correct { at, .. } => Point::written(at).map(|_| at.clone()),
            _ => None,
        };
        let points: BTreeSet<Term> = self.opinions.keys().filter_map(written).collect();
        let q_changed = first || changed.either(q);
        let fresh_points: BTreeSet<Term> = changed
            .for_
            .iter()
            .chain(&changed.against)
            .filter_map(written)
            .collect();
        for x in points {
            let Some(body) = q.at_term(&x) else { continue };
            let fresh = fresh_points.contains(&x);
            let Some(at) = Point::written(&x) else {
                continue;
            };
            let point = || judgement::Value::Point(at.clone());
            if q_changed || fresh {
                if let Some(of_q) = self.opinions.get(q).cloned() {
                    let op = judgement::Op::Instance { q: q.clone() };
                    if let Some(o) = self.apply(op, vec![judgement::Value::Opinion(of_q), point()])
                    {
                        self.add(o);
                    }
                }
            }
            if first || fresh || changed.either(&body) {
                if let Some(of_body) = self.opinion(&body) {
                    let op = judgement::Op::Witness { q: q.clone() };
                    if let Some(o) =
                        self.apply(op, vec![judgement::Value::Opinion(of_body), point()])
                    {
                        self.add(o);
                    }
                }
            }
        }
    }

    /// An all true, or an any false, from every one of its points, when
    /// its ranges hold few enough: each point by the first taking of the
    /// ledger that says so there. One taking a point: the ways to have
    /// every point grow as the product of the ways at each, so the
    /// others, and what the model alone says, are left to each point;
    /// the others are kept in `alike`, for blame.
    fn cases(
        &mut self,
        q: &Prop,
        evidence: &BTreeMap<Prop, Vec<Taking>>,
        settings: &Settings,
    ) -> Option<Opinion> {
        let (Prop::All { over, .. } | Prop::Any { over, .. }) = q else {
            return None;
        };
        let all = matches!(q, Prop::All { .. });
        // The ranges are read whole, the condition after: a set with few
        // points in large ranges is not listed.
        let mut size = num_bigint::BigInt::from(1);
        for (_, lo, hi) in &over.ranges {
            let (Value::Int(lo), Value::Int(hi)) = (lo, hi) else {
                return None;
            };
            size *= (hi - lo).max(num_bigint::BigInt::from(0));
        }
        if size > num_bigint::BigInt::from(settings.cases) {
            return None;
        }
        let listed: Vec<Vec<Value>> = over.points()?.collect::<Option<_>>()?;
        let mut alike = Vec::new();
        let mut cases = Vec::with_capacity(listed.len());
        for x in &listed {
            let body = q.at(x)?;
            // `!p` at the point: `p` taken the other way.
            let (said, value) = match &body {
                Prop::Not(p) => ((**p).clone(), !all),
                _ => (body.clone(), all),
            };
            let mut these = evidence.get(&said)?.iter().filter(|t| t.value == value);
            let first = these.next()?;
            let others: Vec<Taking> = these.cloned().collect();
            if !others.is_empty() {
                alike.push((first.clone(), others));
            }
            let mut o = Opinion::taken(said, vec![first.clone()])?;
            if &body != o.about() {
                o = self.not(o)?;
            }
            if &body != o.about() {
                return None;
            }
            cases.push(judgement::Value::Opinion(o));
        }
        let o = self.apply(judgement::Op::Cases { q: q.clone() }, cases)?;
        self.alike.extend(alike);
        Some(o)
    }
}

/// Who shows an ensure, in words: `the test `name``, or `the checker
/// `name`` (a command that reads a file that is no Rust, gap 35).
fn judge(by: &str) -> String {
    match by.strip_prefix("checker:") {
        Some(name) => format!("the checker `{name}`"),
        None => format!("the test `{}`", by.trim_start_matches("test:")),
    }
}

/// The functions the `when`s of a test's body call: the calls a `let` of
/// its body binds (`when let o = App::drive(..)`, lowered `let`).
fn whens(body: &Expression<Op>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut e = body;
    while let Expression::Apply(Op::Let, args) = e {
        let [value, rest] = args.as_slice() else { break };
        if let Expression::Apply(Op::Call(g, _), _) = &value.body {
            out.insert(g.clone());
        }
        e = &rest.body;
    }
    out
}

/// The verdict rule on rests written as the model writes them
/// (`explain.mitra`): each taking by its voice alone.
#[cfg(test)]
mod tests {
    use super::*;

    // mitra: implements explain::verdict_rule_runs
    #[test]
    fn verdict_rule_runs() {
        type Row<'a> = (&'a [&'a [&'a str]], &'a [&'a [&'a str]], bool, &'a str);
        let rows: &[Row] = &[
            // One of ours: explained by one rest with nothing only we say.
            (&[], &[], false, "explain::Verdict::Unsupported"),
            (&[&[]], &[], false, "explain::Verdict::Explained"),
            (&[&["Model"]], &[], false, "explain::Verdict::Unsupported"),
            (&[&["World"]], &[], false, "explain::Verdict::Explained"),
            (&[&["Link"]], &[], false, "explain::Verdict::Unsupported"),
            (&[&["Model"], &["World"]], &[], false, "explain::Verdict::Explained"),
            (&[&["Link", "Evidence"], &["World", "Evidence"]], &[], false, "explain::Verdict::Explained"),
            (&[&["Link", "World"], &["Model", "Evidence"]], &[], false, "explain::Verdict::Unsupported"),
            // A boundary: assumed, whatever evidence it has, never explained.
            (&[&["World"]], &[], true, "explain::Verdict::Assumed"),
            (&[&["World"], &["Evidence"]], &[], true, "explain::Verdict::Assumed"),
            (&[], &[], true, "explain::Verdict::Assumed"),
            // One against wins over evidence, of either family.
            (&[&["Evidence"]], &[&["Model"]], false, "explain::Verdict::Contradicted"),
            (&[&["Evidence"]], &[&["Evidence"]], true, "explain::Verdict::Contradicted"),
        ];
        for (fors, againsts, boundary, want) in rows {
            let mut n = 0;
            // Each taking is of a proposition of its own.
            let mut takings = |voices: &[&str]| -> BTreeSet<Taking> {
                let mut take = |v: &&str| {
                    n += 1;
                    let by = match *v {
                        "Evidence" => "test:t",
                        "World" => WORLD,
                        "Model" => MODEL,
                        _ => LINK,
                    };
                    Taking { prop: Prop::Named(format!("p{n}")), value: true, count: 1, by: by.to_string() }
                };
                voices.iter().map(&mut take).collect()
            };
            let opinion = Opinion::resting(fors.iter().map(|r| takings(r)).collect(), againsts.iter().map(|r| takings(r)).collect());
            let got = match verdict(Some(&opinion), *boundary) {
                Verdict::Explained => "explain::Verdict::Explained",
                Verdict::Assumed => "explain::Verdict::Assumed",
                Verdict::Contradicted { .. } => "explain::Verdict::Contradicted",
                Verdict::Unsupported => "explain::Verdict::Unsupported",
            };
            let voices = |rs: &[&[&str]]| {
                let rests: Vec<String> = rs.iter().map(|r| format!("[{}]", r.iter().map(|v| format!("explain::Voice::{v}")).collect::<Vec<_>>().join(", "))).collect();
                format!("[{}]", rests.join(", "))
            };
            println!("mitra: row verdict ({}, {}, {boundary}) -> {got}", voices(fors), voices(againsts));
            assert_eq!(&got, want, "{fors:?} {againsts:?}");
        }
    }
}
