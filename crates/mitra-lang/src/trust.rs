//! Trust (the user's design, 2026-12-24): how much the evidence holds
//! each piece of the model, beside its verdict. The verdict is logic; the
//! trust is a calculus on the same network of pieces.
//!
//! A piece of evidence is a voice and what it says: a review and who
//! wrote it, a proof and the checker that ran, a measurement and the
//! test that took it. One voice saying one thing twice is one piece.
//!
//! A piece of the model is held by **routes**: each a set of pieces that,
//! all good, give it. Its belief is the chance that at least one of its
//! routes is good. A piece two routes share is one piece, counted once:
//! two routes are independent only when they share none. So a promise is
//! as weak as what every route of it needs, and stronger than what only
//! one of them needs.
//!
//! A piece of evidence weighs by its kind, a test, a review, an eval or
//! a proof (`[numbers.weights]`), unless `[numbers.voices]` says what its
//! voice does. Evidence of the weight `n` in all makes a statement
//! believed `n / (n + W)`, Subjective Logic's, `W` the prior weight. Each
//! review of a statement weighs what it adds to those before it, so that
//! together they give that number; tests, evals and a proof are each a
//! route of their own.
//!
//! - A claim of our system: seen to hold (one signal for the tests, and
//!   one for the evals, however many runs), reviewed, or proved: the proof, what it assumes of the
//!   world, and that the code does what the model does.
//! - That the code does what the model does: its runs that agree, its
//!   reviews, and Mitra's compiler when it wrote that code. All it
//!   compiled is one signal: a mistake of it may be in each.
//! - A claim of the world, or a require in words: its runs for real and
//!   its reviews. With none it is believed 0, and expected at the base
//!   rate.
//! - A promise: the reviews of its link, and either all the claims and
//!   promises it is from, or its evals run on the system, or the tests a
//!   review of it saw pass. A test on a stub also needs what the world
//!   claims, which the stub plays.
//!
//! What one test saw run is one signal, whatever it holds: two claims
//! only that test saw kept are not two pieces of evidence, though it
//! called a function through another.

use crate::evidence::Ledger;
use crate::explain::{Source, Through, Verdict, Verdicted, CHECK, COMPILER, VERUS};
use crate::judgement::{Opinion, Prop, Taking};
use crate::model::{self, Index, Item, Kind as PartKind, Model, Path, World};
use crate::numbers::{Evidence, Settings};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// One piece of evidence of a statement, and those of the same
/// statement read before it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Signal {
    /// Its voice: the reviewer, the checker, the test that took the first
    /// run. `None` for the statement itself, were it certain: that weighs
    /// nothing, and says what most is to gain from.
    by: Option<(String, Evidence)>,
    before: Vec<usize>,
}

/// How pieces hold another.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Node {
    Signal(usize),
    All(Vec<usize>),
    Any(Vec<usize>),
}

/// A statement evidence speaks of itself: what the world does, that a
/// promise's `from` gives it, that the code does as the model, that a
/// claim of ours was seen kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leaf {
    /// As written on a line: a path, or `the from of a::b`.
    pub name: String,
    /// What the world is claimed to do: a boundary.
    pub world: bool,
    certain: usize,
    node: usize,
}

/// The network of an explanation: what holds each piece.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trust {
    signals: Vec<Signal>,
    nodes: Vec<Node>,
    leaves: Vec<Leaf>,
    of: BTreeMap<Prop, usize>,
    /// The voices that ran a test of an `evals` block.
    evals: BTreeSet<String>,
    /// What says that the code does what the model does: the ties.
    ties: BTreeSet<Prop>,
}

/// What explain gives to read the network from.
pub(crate) struct Read<'a, 'm> {
    pub model: &'a Model,
    pub index: &'a Index<'m>,
    pub ledger: &'a Ledger,
    pub refused: &'a BTreeSet<Path>,
    pub verdicts: &'a [Verdicted],
    pub opinions: &'a BTreeMap<Prop, Opinion>,
    pub sources: &'a BTreeMap<Taking, Source>,
    /// What the world is claimed to do.
    pub world: &'a BTreeSet<Prop>,
    pub numbers: &'a Settings,
    /// The claims seen kept, and at no point broken: who saw each run.
    pub kept: &'a BTreeMap<Prop, BTreeSet<String>>,
    /// The claims proved in the model of code Mitra compiled: what the
    /// proof takes of the code.
    pub carried: &'a BTreeMap<Prop, Through>,
}

/// The voices reviews count by: one a person, one a model, whatever
/// the session (`agent:vendor/model/session`).
pub fn voice(by: &str) -> String {
    match by.strip_prefix("agent:") {
        Some(rest) => format!("agent:{}", rest.split('/').take(2).collect::<Vec<_>>().join("/")),
        None => by.to_string(),
    }
}

/// Whether the type `t` holds values of the record `r`.
pub(crate) fn names(t: &crate::simulation::Type, r: &str) -> bool {
    format!("{t:?}").contains(&format!("{r:?}"))
}

struct Builder<'a, 'm> {
    read: Read<'a, 'm>,
    held: BTreeMap<&'a Prop, &'a Verdict>,
    taken: BTreeMap<&'a Prop, Vec<(&'a Taking, Source)>>,
    trust: Trust,
    /// Statements made, by name.
    made: BTreeMap<String, usize>,
    /// The signals several statements share, by what they are.
    shared: BTreeMap<String, usize>,
    /// The pieces being read: one met inside itself holds nothing.
    open: BTreeSet<Prop>,
    /// The runs that agreed with the model, by function: who took them.
    agreed: BTreeMap<String, BTreeSet<String>>,
    /// The voices that ran a test of an `evals` block.
    evals: BTreeSet<String>,
}

impl Trust {
    pub(crate) fn of(read: Read) -> Trust {
        let held = read.verdicts.iter().map(|v| (&v.prop, &v.verdict)).collect();
        let mut taken: BTreeMap<&Prop, Vec<(&Taking, Source)>> = BTreeMap::new();
        for (t, s) in read.sources {
            taken.entry(&t.prop).or_default().push((t, *s));
        }
        let mut agreed: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (t, s) in read.sources.iter().filter(|(t, _)| t.value) {
            if let (Prop::Correct { function, .. }, Source::Measurement(_)) = (&t.prop, s) {
                agreed.entry(function.clone()).or_default().insert(t.by.clone());
            }
        }
        let is_eval = |p: &Prop| matches!(p, Prop::Named(n) if matches!(read.index.items.get(&read.index.path_of(n)), Some(Item::Test)));
        let evals = read.sources.iter().filter(|(t, s)| matches!(s, Source::Measurement(_)) && is_eval(&t.prop)).map(|(t, _)| t.by.clone()).collect();
        let mut b = Builder {
            held,
            taken,
            trust: Trust::default(),
            made: BTreeMap::new(),
            shared: BTreeMap::new(),
            open: BTreeSet::new(),
            agreed,
            evals,
            read,
        };
        for at in b.read.index.items.keys() {
            b.piece(at);
        }
        for t in &b.read.model.ties {
            let item = t.item.to_string();
            if matches!(b.read.index.items.get(&t.item), Some(Item::Function)) {
                let node = b.code(&item);
                b.trust.of.insert(t.prop(), node);
            }
        }
        b.trust.evals = b.evals;
        b.trust.ties = b.read.model.ties.iter().map(|t| t.prop()).collect();
        b.trust
    }

    /// The kind of what the voice `by` says that no checker proved and no
    /// one reviewed: an eval when it ran one, a test when it did not.
    pub(crate) fn kind_of(&self, by: &str) -> Evidence {
        if self.evals.contains(by) { Evidence::Eval } else { Evidence::Test }
    }

    /// Whether `p` is a tie.
    pub(crate) fn is_tie(&self, p: &Prop) -> bool {
        self.ties.contains(p)
    }

    /// The numbers of this network, by these settings.
    pub fn weighed(&self, settings: &Settings) -> Weighed<'_> {
        let settings = settings.sane();
        let raw: Vec<f64> = self.signals.iter().map(|s| s.by.as_ref().map_or(0.0, |(by, kind)| settings.voice(by, *kind))).collect();
        let weights = self.signals.iter().zip(&raw).map(|(s, w)| {
            let before: f64 = s.before.iter().map(|b| raw[*b]).sum();
            added(before, *w, settings.prior_weight)
        });
        Weighed { trust: self, weights: weights.collect(), base_rate: settings.base_rate, diagrams: Diagrams::default() }
    }

    /// What the piece `p` assumes of the world, whatever way it is held:
    /// each boundary under it but itself, by name.
    pub fn assumes(&self, p: &Prop) -> Vec<&str> {
        let Some(root) = self.of.get(p) else { return vec![] };
        let (mut under, mut todo) = (BTreeSet::new(), vec![*root]);
        while let Some(n) = todo.pop() {
            if under.insert(n) {
                match &self.nodes[n] {
                    Node::Signal(_) => {}
                    Node::All(of) | Node::Any(of) => todo.extend(of),
                }
            }
        }
        self.leaves.iter().filter(|l| l.world && l.node != *root && under.contains(&l.node)).map(|l| l.name.as_str()).collect()
    }

    fn add(&mut self, node: Node) -> usize {
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    fn signal(&mut self, by: Option<(String, Evidence)>, before: Vec<usize>) -> usize {
        self.signals.push(Signal { by, before });
        self.signals.len() - 1
    }
}

/// What a signal of `weight` runs adds to a statement `before` runs hold:
/// the chance it holds it where they do not. Together they give
/// `n / (n + prior)`.
pub fn added(before: f64, weight: f64, prior: f64) -> f64 {
    let all = before + weight + prior;
    match all > 0.0 && weight > 0.0 {
        true => (weight / all).clamp(0.0, 1.0),
        false => 0.0,
    }
}

/// The chance a network holds, split on one of its pieces: good with the
/// chance `w`, it holds with the chance `good`, else `wrong`. A piece is
/// split on once however many routes need it: so it is counted once.
pub fn split(w: f64, good: f64, wrong: f64) -> f64 {
    w * good + (1.0 - w) * wrong
}

impl<'a> Builder<'a, '_> {
    fn stands(&self, p: &Prop) -> bool {
        matches!(self.held.get(p), Some(Verdict::Explained | Verdict::Assumed))
    }

    /// A signal statements share, made once.
    fn shared(&mut self, what: String, by: &str, kind: Evidence) -> usize {
        if let Some(s) = self.shared.get(&what) {
            return *s;
        }
        let s = self.trust.signal(Some((by.to_string(), kind)), vec![]);
        self.shared.insert(what, s);
        s
    }

    /// Who reviewed what is at `at`, its link from `from` or itself, each
    /// voice once.
    fn voices(&self, at: &Path, from: Option<&[Path]>) -> Vec<String> {
        let set = |l: &[Path]| l.iter().cloned().collect::<BTreeSet<Path>>();
        let mut out: Vec<String> = vec![];
        for (i, r) in self.read.ledger.reviews.iter().enumerate() {
            if self.read.refused.contains(&Path::to(&["reviews", &i.to_string()])) || !r.holds || &r.prop != at {
                continue;
            }
            // A review of a promise that saw its run speaks of its link too.
            let of_it = match (&r.from, from) {
                (Some(l), Some(from)) => set(l) == set(from),
                (None, _) => !r.seeing.is_empty() || !matches!(self.read.index.items.get(at), Some(Item::Claim | Item::Ensure(_))),
                (Some(_), None) => false,
            };
            let voice = voice(&r.by);
            if of_it && !out.contains(&voice) {
                out.push(voice);
            }
        }
        out
    }

    /// The statement `name`: held by the signals `runs` or a review of
    /// each of `voices`, so one that more evidence raises.
    fn statement(&mut self, name: &str, runs: Vec<usize>, voices: Vec<String>) -> usize {
        if let Some(n) = self.made.get(name) {
            return *n;
        }
        let mut signals = runs;
        for v in voices {
            let before = signals.clone();
            signals.push(self.trust.signal(Some((v, Evidence::Review)), before));
        }
        let mut any: Vec<usize> = signals.into_iter().map(|s| self.trust.add(Node::Signal(s))).collect();
        let certain = self.trust.signal(None, vec![]);
        any.push(self.trust.add(Node::Signal(certain)));
        let node = self.trust.add(Node::Any(any));
        let world = self.held.get(&Prop::Named(name.to_string())) == Some(&&Verdict::Assumed);
        self.trust.leaves.push(Leaf { name: name.to_string(), world, certain, node });
        self.made.insert(name.to_string(), node);
        node
    }

    /// What the voice `by` saw run: one signal, however many statements
    /// it is of.
    fn run(&mut self, by: &str) -> usize {
        let kind = if self.evals.contains(by) { Evidence::Eval } else { Evidence::Test };
        self.shared(format!("what {by} saw run"), by, kind)
    }

    /// What Mitra's compiler says of all it compiled: one signal, since
    /// what it gets wrong it gets wrong wherever it writes the same.
    fn compiler(&mut self) -> usize {
        self.shared("what Mitra's compiler writes".to_string(), COMPILER, Evidence::Compiler)
    }

    /// The runs of the voices `by`: the tests' count for one, and the
    /// evals' for one, whatever their number. Each is the run of the voice
    /// that weighs most, and of those the one that saw the fewest other
    /// things, so that two pieces share a run only where they must.
    fn runs_of(&mut self, by: &BTreeSet<String>) -> Vec<usize> {
        let (evals, tests): (BTreeSet<&String>, BTreeSet<&String>) = by.iter().partition(|b| self.evals.contains(*b));
        let one = |of: BTreeSet<&String>, kind| {
            let others = |by: &String| self.agreed.values().chain(self.read.kept.values()).filter(|s| s.contains(by)).count();
            let weight = |by: &String| self.read.numbers.voice(by, kind);
            of.into_iter().min_by(|a, b| weight(b).total_cmp(&weight(a)).then_with(|| others(a).cmp(&others(b)))).cloned()
        };
        let runs = [one(tests, Evidence::Test), one(evals, Evidence::Eval)];
        runs.into_iter().flatten().map(|by| self.run(&by)).collect()
    }

    /// The runs of the function `f` seen to agree with the model.
    fn runs(&mut self, f: &str) -> Vec<usize> {
        let by = self.agreed.get(f).cloned().unwrap_or_default();
        self.runs_of(&by)
    }

    /// That the code of `f` does what the model says it does: its runs that
    /// agree, Mitra's compiler when it wrote it, and the reviews of its tie.
    fn code(&mut self, f: &str) -> usize {
        let at = self.read.index.path_of(f);
        let mut first = self.runs(f);
        let compiled = |(i, t): (usize, &model::Tie)| t.item == at && !self.read.refused.contains(&Path::to(&["compiled", &i.to_string()]));
        if self.read.ledger.compiled.iter().enumerate().any(compiled) {
            first.push(self.compiler());
        }
        let voices = self.voices(&at, None);
        self.statement(&format!("the code of {f}"), first, voices)
    }

    /// The claims of the world on what the functions `through` reach.
    fn of_world(&mut self, through: &BTreeSet<String>) -> Vec<usize> {
        let claims: Vec<Path> = self
            .read
            .world
            .iter()
            .filter_map(|p| match p {
                Prop::Named(n) if through.iter().any(|f| n.strip_prefix(f.as_str()).is_some_and(|r| r.starts_with("::"))) => Some(self.read.index.path_of(n)),
                _ => None,
            })
            .collect();
        claims.iter().filter_map(|c| self.piece(c)).collect()
    }

    /// The network of the piece at `at`, `None` when nothing holds it.
    fn piece(&mut self, at: &Path) -> Option<usize> {
        let prop = self.read.index.prop_at(at)?;
        if let Some(n) = self.trust.of.get(&prop) {
            return Some(*n);
        }
        if !self.stands(&prop) || !self.open.insert(prop.clone()) {
            return None;
        }
        let item = *self.read.index.items.get(at)?;
        let node = match item {
            _ if self.held.get(&prop) == Some(&&Verdict::Assumed) => {
                let first = self.taken_by(&prop);
                let voices = self.voices(at, None);
                self.statement(&at.to_string(), first, voices)
            }
            Item::Claim => self.claim(at, &prop),
            Item::Test => self.test(at, &prop),
            Item::Rule(rule) if self.read.index.shows(at, rule) == Some(true) => self.proof(&prop, CHECK, vec![]),
            Item::Require(r) => match &r.from {
                model::Source::Ensure(e) => self.piece(e).unwrap_or_else(|| self.rests(&prop)),
                model::Source::Prose(_) => self.rests(&prop),
            },
            Item::Ensure(e) => self.promise(at, &prop, &e.from),
            _ => self.rests(&prop),
        };
        self.open.remove(&prop);
        self.trust.of.insert(prop, node);
        Some(node)
    }

    /// The runs that took `prop` true.
    fn taken_by(&mut self, prop: &Prop) -> Vec<usize> {
        let first = self.taken.get(prop).and_then(|ts| ts.iter().find(|(t, s)| t.value && matches!(s, Source::Measurement(_) | Source::Path(_))));
        match first.copied() {
            Some((t, s)) => self.ran(t, s),
            None => vec![],
        }
    }

    /// The runs behind the taking `t`; none when no run took it.
    fn ran(&mut self, t: &Taking, source: Source) -> Vec<usize> {
        let by = match source {
            Source::Measurement(_) => t.by.clone(),
            // Read on the way of a run: that run.
            Source::Path(i) => match self.read.ledger.measurements.get(i) {
                Some(m) => m.by.clone(),
                None => return vec![],
            },
            Source::Compiler(_) => return vec![self.compiler()],
            _ => return vec![],
        };
        match &t.prop {
            Prop::Correct { function, .. } if self.agreed.contains_key(function) => self.runs(function),
            claim if self.read.kept.contains_key(claim) => self.runs_of(&self.read.kept[claim]),
            _ => vec![self.run(&by)],
        }
    }

    /// A proof of `prop` by `checker`, given `with`.
    fn proof(&mut self, prop: &Prop, checker: &str, with: Vec<usize>) -> usize {
        let s = self.shared(format!("{} proved by {checker}", crate::print::print_prop(prop)), checker, Evidence::Proof);
        let node = self.trust.add(Node::Signal(s));
        self.trust.add(Node::All([vec![node], with].concat()))
    }

    /// Held by any of these signals.
    fn any_of(&mut self, signals: Vec<usize>) -> usize {
        let any = signals.into_iter().map(|s| self.trust.add(Node::Signal(s))).collect();
        self.trust.add(Node::Any(any))
    }

    fn claim(&mut self, at: &Path, prop: &Prop) -> usize {
        let owner = Path { names: at.names[..at.names.len().saturating_sub(1)].to_vec() }.to_string();
        let reached = match self.read.index.functions.get(&owner).and_then(|f| f.body.as_ref()) {
            Some(body) => crate::explain::reached(self.read.index, body).0,
            None => BTreeSet::new(),
        };
        let sources: Vec<Source> = self.taken.get(prop).into_iter().flatten().filter(|(t, _)| t.value).map(|(_, s)| *s).collect();
        let mut any = vec![];
        let first = self.taken_by(prop);
        let voices = self.voices(at, None);
        if !first.is_empty() || !voices.is_empty() {
            let seen = self.statement(&at.to_string(), first, voices);
            // Runs given what the world answered say no more than that it does.
            let world = self.of_world(&reached);
            any.push(self.trust.add(Node::All([vec![seen], world].concat())));
        }
        if self.read.index.functions.contains_key(&owner) && self.read.opinions.get(prop).is_some_and(|_| self.lent(at)) {
            let mut with = vec![self.code(&owner)];
            with.extend(self.of_world(&reached));
            any.push(self.proof(prop, CHECK, with));
        }
        if let Some(through) = self.read.carried.get(prop).cloned() {
            let given: Vec<usize> = through.claims.iter().filter_map(|c| self.piece(c)).collect();
            if given.len() == through.claims.len() {
                let mut with: Vec<usize> = through.compiled.iter().chain(&through.written).map(|f| self.code(f)).collect();
                with.extend(given);
                with.extend(self.of_world(&reached));
                any.push(self.proof(prop, CHECK, with));
            }
        }
        if sources.iter().any(|s| matches!(s, Source::Prover(_))) {
            let with = self.of_world(&reached);
            any.push(self.proof(prop, VERUS, with));
        }
        match any.is_empty() {
            true => self.rests(prop),
            false => self.trust.add(Node::Any(any)),
        }
    }

    /// Whether the model's proof of the claim at `at` is lent to the
    /// system: each of its cases measured.
    fn lent(&self, at: &Path) -> bool {
        let way = crate::explain::as_the_model(at);
        [Prop::Named(at.to_string()), way].iter().any(|p| self.taken.get(p).into_iter().flatten().any(|(_, s)| *s == Source::Lent))
    }

    /// A test of an `evals` block run on the system; on a stub, also what
    /// the world claims of what the stub plays.
    fn test(&mut self, at: &Path, prop: &Prop) -> usize {
        let runs = self.taken_by(prop);
        if runs.is_empty() {
            return self.rests(prop);
        }
        let run = self.any_of(runs);
        let (Some(owner), Some(name)) = (at.names.first(), at.names.last()) else { return run };
        let stubbed: BTreeSet<&str> = self
            .read
            .model
            .parts
            .iter()
            .filter(|p| &p.name == owner)
            .flat_map(|p| p.worlds.iter())
            .filter(|(t, _, w)| t == name && matches!(w, World::Stub))
            .map(|(_, env, _)| env.as_str())
            .collect();
        let body = self.read.index.functions.get(&at.to_string()).and_then(|f| f.body.as_ref());
        let through: BTreeSet<String> = body
            .map(|b| crate::explain::reached(self.read.index, b).0)
            .unwrap_or_default()
            .into_iter()
            .filter(|f| f.rsplit_once("::").is_some_and(|(p, _)| stubbed.contains(p)))
            .collect();
        let world = self.of_world(&through);
        self.trust.add(Node::All([vec![run], world].concat()))
    }

    /// Whether the test at `test` says something of a promise of `part`:
    /// one of an environment only when it plays it live or on replays.
    fn speaks(&self, test: &Path, part: &str) -> bool {
        let parts = &self.read.model.parts;
        if !parts.iter().any(|p| p.name == part && p.kind == PartKind::Environment) {
            return true;
        }
        let owner = test.names[..test.names.len().saturating_sub(1)].join("::");
        let name = test.names.last().cloned().unwrap_or_default();
        parts.iter().filter(|p| p.name == owner).any(|p| {
            p.worlds.iter().any(|(t, env, w)| *t == name && env == part && matches!(w, World::Live | World::Replay(_)))
        })
    }

    /// A promise: by each of its lists, the reviews of its link with
    /// either what it is from, or its tests; or by a run that judged it.
    fn promise(&mut self, at: &Path, prop: &Prop, lists: &[Vec<Path>]) -> usize {
        let part = at.names[..at.names.len().saturating_sub(1)].join("::");
        let mut any = vec![];
        for (k, list) in lists.iter().enumerate() {
            let all_stand = list.iter().all(|p| self.read.index.prop_at(p).is_some_and(|p| self.stands(&p)));
            let voices = self.voices(at, Some(list));
            if !all_stand || voices.is_empty() {
                continue;
            }
            let name = match lists.len() {
                1 => format!("the from of {at}"),
                _ => format!("the from of {at}, list {}", k + 1),
            };
            let link = self.statement(&name, vec![], voices);
            let tests: Vec<&Path> = list.iter().filter(|p| matches!(self.read.index.items.get(*p), Some(Item::Test))).collect();
            let others: Vec<&Path> = list.iter().filter(|p| !tests.contains(p)).collect();
            let mut ways: Vec<usize> = self.seen(at).into_iter().collect();
            let given: Vec<usize> = others.iter().filter_map(|p| self.piece(p)).collect();
            if !given.is_empty() && given.len() == others.len() {
                ways.push(self.trust.add(Node::All(given)));
            }
            // Its tests are one signal: the first that says something of it.
            if let Some(t) = tests.iter().find(|t| self.speaks(t, &part)) {
                ways.extend(self.piece(t));
            }
            let held = self.trust.add(Node::Any(ways));
            any.push(self.trust.add(Node::All(vec![link, held])));
        }
        // Said to hold by a review that saw it run, with no list it is from.
        if any.is_empty() && lists.is_empty() {
            if let Some(seen) = self.seen(at) {
                let voices = self.voices(at, None);
                let link = self.statement(&format!("the review of {at}"), vec![], voices);
                any.push(self.trust.add(Node::All(vec![link, seen])));
            }
        }
        match any.is_empty() {
            true => self.rests(prop),
            false => self.trust.add(Node::Any(any)),
        }
    }

    /// The tests a review of the promise at `at` saw pass: one signal.
    fn seen(&mut self, at: &Path) -> Option<usize> {
        let reviews = self.read.ledger.reviews.iter().enumerate();
        let by = reviews
            .filter(|(i, r)| r.holds && r.from.is_none() && &r.prop == at && !self.read.refused.contains(&Path::to(&["reviews", &i.to_string()])))
            .find_map(|(_, r)| r.seeing.first().cloned())?;
        let s = self.run(&by);
        Some(self.trust.add(Node::Signal(s)))
    }

    /// What judgement found it to follow from, for a piece read no other
    /// way: each set of takings with nothing only the model says a route,
    /// the smallest first.
    fn rests(&mut self, prop: &Prop) -> usize {
        const MOST: usize = 64;
        let mut routes = vec![];
        let sets = self.read.opinions.get(prop).map(|o| o.rests_for().clone()).unwrap_or_default();
        let mut sets: Vec<BTreeSet<Taking>> = sets.into_iter().filter(|r| r.iter().all(crate::explain::evidenced)).collect();
        sets.sort_by_key(BTreeSet::len);
        for rest in sets.iter().take(MOST) {
            let mut all = vec![];
            for t in rest {
                // A rule explain wrote is no evidence, only how it reads some.
                if matches!(self.read.sources.get(t), Some(Source::Written | Source::Named)) {
                    continue;
                }
                let source = self.read.sources.get(t).copied();
                let mut by = match source.filter(|_| t.value) {
                    Some(s) => self.ran(t, s),
                    None => vec![],
                };
                if by.is_empty() {
                    let kind = match source {
                        Some(Source::Review(_)) => Evidence::Review,
                        Some(Source::Proof | Source::Prover(_)) => Evidence::Proof,
                        _ => Evidence::Test,
                    };
                    by.push(self.shared(format!("{} by {}", crate::print::print_prop(&t.prop), t.by), &voice(&t.by), kind));
                }
                all.push(self.any_of(by));
            }
            routes.push(self.trust.add(Node::All(all)));
        }
        self.trust.add(Node::Any(routes))
    }
}

/// A network with its weights: the belief of each piece.
pub struct Weighed<'t> {
    trust: &'t Trust,
    weights: Vec<f64>,
    base_rate: f64,
    diagrams: Diagrams,
}

impl Weighed<'_> {
    /// The belief that the piece holds: `None` when it is no piece of the
    /// network, or does not stand.
    pub fn belief(&mut self, p: &Prop) -> Option<f64> {
        let node = *self.trust.of.get(p)?;
        Some(self.of(node))
    }

    fn of(&mut self, node: usize) -> f64 {
        match self.diagrams.node(self.trust, node) {
            Some(d) => self.diagrams.chance(d, &self.weights, &mut HashMap::new()),
            None => self.least(node),
        }
    }

    /// A belief no greater than the piece's, when it has too many ways to
    /// read them all: of several routes the best, of several pieces the
    /// product.
    fn least(&self, node: usize) -> f64 {
        match &self.trust.nodes[node] {
            Node::Signal(s) => self.weights[*s],
            Node::All(all) => all.iter().map(|n| self.least(*n)).product(),
            Node::Any(any) => any.iter().map(|n| self.least(*n)).fold(0.0, f64::max),
        }
    }

    /// The statement under `p` that, were it certain, would raise its
    /// belief most, with what it is itself expected at: where to put the
    /// next evidence. When none would alone, as several nobody showed are
    /// needed together, the first of those.
    pub fn weakest(&mut self, p: &Prop) -> Option<(String, f64)> {
        let node = *self.trust.of.get(p)?;
        let root = self.diagrams.node(self.trust, node)?;
        let under = self.diagrams.under(root);
        let now = self.diagrams.chance(root, &self.weights, &mut HashMap::new());
        let mut best: Option<(f64, &Leaf)> = None;
        for leaf in self.trust.leaves.iter().filter(|l| l.node != node && under.contains(&l.certain)) {
            let mut weights = self.weights.clone();
            weights[leaf.certain] = 1.0;
            let gain = self.diagrams.chance(root, &weights, &mut HashMap::new()) - now;
            if gain > 1e-9 && best.as_ref().is_none_or(|(g, _)| gain > g + 1e-9) {
                best = Some((gain, leaf));
            }
        }
        let leaf = match best {
            Some((_, leaf)) => leaf.clone(),
            None => {
                let unshown: Vec<&Leaf> = self.trust.leaves.iter().filter(|l| l.node != node && under.contains(&l.certain) && self.of(l.node) == 0.0).collect();
                let mut weights = self.weights.clone();
                unshown.iter().for_each(|l| weights[l.certain] = 1.0);
                let all = self.diagrams.chance(root, &weights, &mut HashMap::new());
                let needed = |l: &&&Leaf| {
                    let mut without = weights.clone();
                    without[l.certain] = 0.0;
                    all > self.diagrams.chance(root, &without, &mut HashMap::new()) + 1e-9
                };
                (*unshown.iter().find(needed).or(unshown.first())?).clone()
            }
        };
        let b = self.of(leaf.node);
        Some((leaf.name, b + self.base_rate * (1.0 - b)))
    }
}

/// Reduced ordered decision diagrams: a network read so that each signal
/// is asked once, however many routes share it, which gives the exact
/// chance. 0 is false, 1 true.
#[derive(Default)]
struct Diagrams {
    /// The signal asked, what follows when it is wrong, when it is good.
    nodes: Vec<(usize, usize, usize)>,
    unique: HashMap<(usize, usize, usize), usize>,
    known: HashMap<(bool, usize, usize), usize>,
    of: HashMap<usize, Option<usize>>,
}

/// The most nodes a network's diagrams hold: past it, a lower bound.
const MOST: usize = 1 << 20;

impl Diagrams {
    fn ask(&self, d: usize) -> usize {
        match d {
            0 | 1 => usize::MAX,
            _ => self.nodes[d - 2].0,
        }
    }

    fn make(&mut self, signal: usize, wrong: usize, good: usize) -> Option<usize> {
        if wrong == good {
            return Some(wrong);
        }
        if let Some(d) = self.unique.get(&(signal, wrong, good)) {
            return Some(*d);
        }
        if self.nodes.len() >= MOST {
            return None;
        }
        self.nodes.push((signal, wrong, good));
        let d = self.nodes.len() + 1;
        self.unique.insert((signal, wrong, good), d);
        Some(d)
    }

    /// Both `a` and `b`, or, when not `both`, either.
    fn join(&mut self, both: bool, a: usize, b: usize) -> Option<usize> {
        let (stops, passes) = if both { (0, 1) } else { (1, 0) };
        if a == stops || b == stops {
            return Some(stops);
        }
        if a == passes || a == b {
            return Some(b);
        }
        if b == passes {
            return Some(a);
        }
        let key = (both, a.min(b), a.max(b));
        if let Some(d) = self.known.get(&key) {
            return Some(*d);
        }
        let signal = self.ask(a).min(self.ask(b));
        let sides = |s: &Self, d: usize| match s.ask(d) == signal {
            true => (s.nodes[d - 2].1, s.nodes[d - 2].2),
            false => (d, d),
        };
        let ((a0, a1), (b0, b1)) = (sides(self, a), sides(self, b));
        let wrong = self.join(both, a0, b0)?;
        let good = self.join(both, a1, b1)?;
        let d = self.make(signal, wrong, good)?;
        self.known.insert(key, d);
        Some(d)
    }

    fn node(&mut self, trust: &Trust, node: usize) -> Option<usize> {
        if let Some(d) = self.of.get(&node) {
            return *d;
        }
        let d = match &trust.nodes[node] {
            Node::Signal(s) => self.make(*s, 0, 1),
            Node::All(of) => self.folded(trust, true, of),
            Node::Any(of) => self.folded(trust, false, of),
        };
        self.of.insert(node, d);
        d
    }

    fn folded(&mut self, trust: &Trust, both: bool, of: &[usize]) -> Option<usize> {
        let mut out = usize::from(both);
        for n in of {
            let d = self.node(trust, *n)?;
            out = self.join(both, out, d)?;
        }
        Some(out)
    }

    fn chance(&self, d: usize, weights: &[f64], known: &mut HashMap<usize, f64>) -> f64 {
        if d < 2 {
            return d as f64;
        }
        if let Some(c) = known.get(&d) {
            return *c;
        }
        let (signal, wrong, good) = self.nodes[d - 2];
        let w = weights[signal];
        let c = split(w, self.chance(good, weights, known), self.chance(wrong, weights, known));
        known.insert(d, c);
        c
    }

    /// The signals `d` asks.
    fn under(&self, d: usize) -> BTreeSet<usize> {
        let (mut out, mut seen, mut todo) = (BTreeSet::new(), BTreeSet::new(), vec![d]);
        while let Some(d) = todo.pop() {
            if d > 1 && seen.insert(d) {
                let (signal, wrong, good) = self.nodes[d - 2];
                out.insert(signal);
                todo.extend([wrong, good]);
            }
        }
        out
    }
}
