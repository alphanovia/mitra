//! Strength: a word for a promise's number (the user's choice,
//! 2026-12-24): fragile, firm above `[numbers] firm`, strong above
//! `[numbers] strong`. It has no rule of its own: the number is the
//! calculus' (`src/trust.rs`).
//!
//! Beside it, what evidence there is under the promise, of three kinds,
//! for the ask that says how to make it stronger (X023):
//!
//! - **proof**: a claim or rule the promise rests on (`from`) that the
//!   model proves (the model column says `proved`), or that Verus proves
//!   on the Rust Mitra wrote;
//! - **measure**: a claim or rule it rests on that the system's
//!   measurements hold;
//! - **scenario**: a test of an `evals` block it rests on, measured
//!   right on the system. For a promise of an environment, only a test
//!   that plays that environment live or on replays counts: a stub says
//!   what the world answers, not that it answers so;
//!
//! and the voices that reviewed its link.

use crate::evidence::Ledger;
use crate::explain::{Source, Verdict, Verdicted};
use crate::judgement::{Opinion, Prop, Taking};
use crate::model::{Index, Item, Kind as PartKind, Model, Path, World};
use std::collections::{BTreeMap, BTreeSet};

/// How firmly a promise stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Strength {
    Fragile,
    Firm,
    Strong,
}

impl std::fmt::Display for Strength {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Strength::Fragile => "fragile",
            Strength::Firm => "firm",
            Strength::Strong => "strong",
        })
    }
}

/// A kind of evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Proof,
    Measure,
    Scenario,
}

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Kind::Proof => "proof",
            Kind::Measure => "measure",
            Kind::Scenario => "scenario",
        })
    }
}

/// The strength of one promise, and what makes it so.
#[derive(Clone, Debug, PartialEq)]
pub struct Strengthened {
    pub at: Path,
    pub strength: Strength,
    /// The kinds of evidence under it.
    pub kinds: BTreeSet<Kind>,
    /// The distinct voices that reviewed its narrowing.
    pub voices: Vec<String>,
    /// The `from` list it was read from: the one that gives it the most.
    pub from: Vec<Path>,
    /// Its number, which the word names.
    pub number: f64,
    /// The statement under it that evidence would raise it most by, and
    /// that statement's number.
    pub weakest: Option<(String, f64)>,
    /// The functions its claims are of, first first: where a first
    /// scenario comes from.
    pub functions: Vec<Path>,
}

impl Strengthened {
    /// What it lacks to be strong, the next piece first, each said.
    pub fn missing(&self) -> Vec<String> {
        let mut out = vec![];
        if let Some((name, number)) = &self.weakest {
            out.push(format!("its weakest piece is {}, {number:.2}", said(name)));
        }
        if !self.kinds.contains(&Kind::Scenario) {
            out.push("no evals of its own measured on the system".to_string());
        }
        if self.voices.is_empty() {
            out.push("no one reviewed that its `from` covers its sentence".to_string());
        }
        if !self.kinds.contains(&Kind::Measure) {
            out.push("nothing it rests on is measured on the system".to_string());
        }
        if !self.kinds.contains(&Kind::Proof) {
            out.push("nothing it rests on is proved".to_string());
        }
        if self.voices.len() == 1 {
            out.push(format!("one voice reviewed its `from` ({}), and no other", self.voices[0]));
        }
        out
    }
}

/// A statement's name on a line: a path in quotes, words as they are.
fn said(name: &str) -> String {
    match name.rsplit_once(' ') {
        None => format!("`{name}`"),
        Some((words, path)) if path.contains("::") => format!("{words} `{path}`"),
        Some(_) => name.to_string(),
    }
}

/// What judging gave: the verdicts, and what they rest on.
pub(crate) struct Judged<'a> {
    pub(crate) verdicts: &'a [Verdicted],
    pub(crate) opinions: &'a BTreeMap<Prop, Opinion>,
    pub(crate) sources: &'a BTreeMap<Taking, Source>,
}

/// The strength of every promise that stands, in the order of the model.
#[allow(clippy::too_many_arguments)]
pub(crate) fn strengths(
    model: &Model,
    index: &Index,
    ledger: &Ledger,
    refused: &BTreeSet<Path>,
    judged: &Judged,
    proved: &BTreeSet<Path>,
    trust: &crate::trust::Trust,
    numbers: &crate::numbers::Settings,
) -> Vec<Strengthened> {
    let mut weighed = trust.weighed(numbers);
    let held: BTreeMap<Prop, &Verdict> = judged.verdicts.iter().map(|v| (v.prop.clone(), &v.verdict)).collect();
    let mut on = On {
        model,
        index,
        ledger,
        refused,
        held,
        opinions: judged.opinions,
        sources: judged.sources,
        proved,
        known: BTreeMap::new(),
        open: BTreeSet::new(),
    };
    let mut out = vec![];
    for at in promises(model, index) {
        if on.stands(&at) {
            let prop = Prop::Named(at.to_string());
            let mut s = on.of(&at);
            let b = weighed.belief(&prop).unwrap_or(0.0);
            s.number = b + numbers.base_rate * (1.0 - b);
            s.strength = numbers.word(s.number);
            s.weakest = weighed.weakest(&prop);
            out.push(s);
        }
    }
    out
}

/// The promises of the model, but std's, in its order.
pub(crate) fn promises(model: &Model, index: &Index) -> Vec<Path> {
    index
        .items
        .iter()
        .filter(|(at, i)| matches!(i, Item::Ensure(_)) && !of_std(model, at))
        .map(|(at, _)| at.clone())
        .collect()
}

fn of_std(model: &Model, at: &Path) -> bool {
    let part = at.names[..at.names.len().saturating_sub(1)].join("::");
    model
        .parts
        .iter()
        .any(|p| p.name == part && p.file.as_deref().is_some_and(|f| f.starts_with("std/")))
}

/// The promises of the model (std's left out) that rest on no test of an
/// `evals` block in any of their `from` lists, and all of them: what
/// `check` can say of strength with no evidence.
pub fn without_evals(model: &Model) -> (usize, usize) {
    let index = Index::of(model);
    let all = promises(model, &index);
    let none = all
        .iter()
        .filter(|at| match index.items.get(*at) {
            Some(Item::Ensure(e)) => !e.from.iter().flatten().any(|p| matches!(index.items.get(p), Some(Item::Test))),
            _ => true,
        })
        .count();
    (none, all.len())
}

/// The functions the claims and rules of `from` are of, first first.
pub(crate) fn functions_of(index: &Index, from: &[Path]) -> Vec<Path> {
    let mut out = vec![];
    for p in from {
        if !matches!(index.items.get(p), Some(Item::Claim | Item::Rule(_))) {
            continue;
        }
        let function = Path { names: p.names[..p.names.len().saturating_sub(1)].to_vec() };
        if matches!(index.items.get(&function), Some(Item::Function)) && !out.contains(&function) {
            out.push(function);
        }
    }
    out
}

/// A first `evals` block for the promise `name`, written from the first
/// fact of `function`: its givens, its call, what it gives. With no
/// fact, the call with `…` to fill in.
pub(crate) fn scenario(model: &Model, index: &Index, name: &str, function: Option<&Path>) -> String {
    let block = format!("{name}_scenarios");
    let Some(at) = function else {
        return format!("evals {block} {{\n    test first {{\n        when let r = …;\n        then …;\n    }}\n}}");
    };
    let path = at.to_string();
    // A test is a function of its part: a name no item of it has yet.
    let own = at.names.last().cloned().unwrap_or_default();
    let part = &at.names[..at.names.len().saturating_sub(1)];
    let free = |n: &String| {
        let mut p = part.to_vec();
        p.push(n.clone());
        !index.items.contains_key(&Path { names: p })
    };
    let test = std::iter::once(format!("{own}_runs"))
        .chain((2..).map(|i| format!("{own}_runs{i}")))
        .find(free)
        .unwrap_or_default();
    let fact = index.functions.get(&path).and_then(|f| f.facts.first());
    let mut lines = vec![];
    let mut stubs: Vec<String> = vec![];
    match fact {
        Some(fact) => {
            for (g, args, v) in &fact.given.0 {
                let args: Vec<String> = args
                    .iter()
                    .map(|a| a.as_ref().map_or("_".to_string(), crate::print::value))
                    .collect();
                lines.push(format!("given {g}({}) -> {};", args.join(", "), crate::print::value(v)));
                let env = g.rsplit_once("::").map(|(p, _)| p.to_string()).unwrap_or_default();
                let environment = model.parts.iter().any(|p| p.name == env && p.kind == PartKind::Environment);
                if environment && !stubs.contains(&env) {
                    stubs.push(env);
                }
            }
            let args: Vec<String> = fact.takes.iter().map(crate::print::value).collect();
            lines.push(format!("when let r = {path}({});", args.join(", ")));
            match &fact.gives {
                Some(v) => lines.push(format!("then r == {};", crate::print::value(v))),
                None => lines.push("then …;".to_string()),
            }
        }
        None => {
            lines.push(format!("when let r = {path}(…);"));
            lines.push("then …;".to_string());
        }
    }
    let mut out = format!("evals {block} {{\n");
    if !stubs.is_empty() {
        out.push_str(&format!("    stub {};\n", stubs.join(", ")));
    }
    out.push_str(&format!("    test {test} {{\n"));
    for l in lines {
        out.push_str(&format!("        {l}\n"));
    }
    out.push_str("    }\n}");
    out
}

struct On<'a, 'm> {
    model: &'a Model,
    index: &'a Index<'m>,
    ledger: &'a Ledger,
    refused: &'a BTreeSet<Path>,
    held: BTreeMap<Prop, &'a Verdict>,
    opinions: &'a BTreeMap<Prop, Opinion>,
    sources: &'a BTreeMap<Taking, Source>,
    proved: &'a BTreeSet<Path>,
    known: BTreeMap<Path, Strengthened>,
    /// The promises being read: one met again inside itself is fragile.
    open: BTreeSet<Path>,
}

impl On<'_, '_> {
    /// Whether what is at `at` stands on the system: explained or assumed.
    fn stands(&self, at: &Path) -> bool {
        matches!(
            self.held.get(&Prop::Named(at.to_string())),
            Some(Verdict::Explained | Verdict::Assumed)
        )
    }

    /// Whether what is at `at` stands on something seen of the system, not
    /// on proofs alone: a proof is one kind of evidence, not two.
    fn measured(&self, at: &Path) -> bool {
        let seen = |t: &Taking| {
            matches!(self.sources.get(t), Some(Source::Measurement(_) | Source::Ruling(_) | Source::Review(_) | Source::Path(_) | Source::Lent))
        };
        let held = self.opinions.get(&Prop::Named(at.to_string()));
        self.stands(at) && held.is_some_and(|o| o.rests_for().iter().flatten().any(seen))
    }

    /// Whether Verus proved the claim at `at` on the code written.
    fn proved_in_code(&self, at: &Path) -> bool {
        let named = Prop::Named(at.to_string());
        self.sources.iter().any(|(t, s)| t.prop == named && matches!(s, Source::Prover(_)))
    }

    /// Whether the test at `test` was measured right on the system, in a
    /// world that counts for a promise of `part`.
    fn scenario(&self, test: &Path, part: &str) -> bool {
        let named = Prop::Named(test.to_string());
        let measured = self.sources.iter().any(|(t, s)| {
            t.prop == named && t.value && !matches!(s, Source::Model)
        });
        let failed = self.sources.iter().any(|(t, s)| {
            t.prop == named && !t.value && !matches!(s, Source::Model)
        });
        if !measured || failed {
            return false;
        }
        let environment = self
            .model
            .parts
            .iter()
            .any(|p| p.name == part && p.kind == PartKind::Environment);
        if !environment {
            return true;
        }
        // A promise of an environment: its own world played for real.
        let owner = test.names[..test.names.len().saturating_sub(1)].join("::");
        let name = test.names.last().cloned().unwrap_or_default();
        self.model.parts.iter().filter(|p| p.name == owner).any(|p| {
            p.worlds
                .iter()
                .any(|(t, env, w)| *t == name && env == part && matches!(w, World::Live | World::Replay(_)))
        })
    }

    /// The distinct voices that reviewed `list` as the link of `at`.
    fn voices(&self, at: &Path, list: &[Path]) -> Vec<String> {
        let set: BTreeSet<&Path> = list.iter().collect();
        let mut voices: Vec<String> = vec![];
        for (i, r) in self.ledger.reviews.iter().enumerate() {
            if self.refused.contains(&Path::to(&["reviews", &i.to_string()])) || !r.holds || &r.prop != at {
                continue;
            }
            let Some(from) = &r.from else { continue };
            if from.iter().collect::<BTreeSet<_>>() == set && !voices.contains(&r.by) {
                voices.push(r.by.clone());
            }
        }
        voices
    }

    fn of(&mut self, at: &Path) -> Strengthened {
        if let Some(s) = self.known.get(at) {
            return s.clone();
        }
        let fragile = |from: Vec<Path>| Strengthened {
            at: at.clone(),
            strength: Strength::Fragile,
            kinds: BTreeSet::new(),
            voices: vec![],
            from,
            number: 0.0,
            weakest: None,
            functions: vec![],
        };
        if !self.open.insert(at.clone()) {
            return fragile(vec![]);
        }
        let lists = match self.index.items.get(at) {
            Some(Item::Ensure(e)) => e.from.clone(),
            _ => vec![],
        };
        let part = at.names[..at.names.len().saturating_sub(1)].join("::");
        let mut best = fragile(vec![]);
        for list in &lists {
            let s = self.list(at, &part, list);
            if (s.kinds.len(), s.voices.len()) > (best.kinds.len(), best.voices.len())
                || best.from.is_empty()
            {
                best = s;
            }
        }
        self.open.remove(at);
        self.known.insert(at.clone(), best.clone());
        best
    }

    /// The strength `at` gets from one of its lists.
    fn list(&mut self, at: &Path, part: &str, list: &[Path]) -> Strengthened {
        let mut kinds = BTreeSet::new();
        for p in list {
            match self.index.items.get(p) {
                Some(Item::Test) => {
                    if self.scenario(p, part) {
                        kinds.insert(Kind::Scenario);
                    }
                }
                Some(Item::Claim | Item::Rule(_)) => {
                    if self.proved.contains(p) || self.proved_in_code(p) {
                        kinds.insert(Kind::Proof);
                    }
                    if self.measured(p) {
                        kinds.insert(Kind::Measure);
                    }
                }
                Some(Item::Require(r)) => match &r.from {
                    crate::model::Source::Prose(_) => {}
                    crate::model::Source::Ensure(e) => {
                        let inner = self.of(e);
                        kinds.extend(inner.kinds.iter().filter(|k| **k != Kind::Scenario));
                    }
                },
                Some(Item::Ensure(_)) => {
                    let inner = self.of(p);
                    kinds.extend(inner.kinds.iter().filter(|k| **k != Kind::Scenario));
                }
                _ => {}
            }
        }
        let voices = self.voices(at, list);
        Strengthened {
            at: at.clone(),
            strength: Strength::Fragile,
            kinds,
            voices,
            from: list.to_vec(),
            number: 0.0,
            weakest: None,
            functions: functions_of(self.index, list),
        }
    }
}
