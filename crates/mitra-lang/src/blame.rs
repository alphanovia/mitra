//! Blame (`docs/design/blame.md`): which evidence is wrong, given the model
//! explains the system? The third question.
//!
//! Where explain finds a proposition both true and false, the takings of
//! a set it follows true from and of one it follows false from cannot
//! all hold: a conflict. What can be doubted is a suspect: a measurement
//! or a review of the ledger, whole, or a taking of the model's own or
//! of a check. A diagnosis is a smallest set of suspects whose dropping
//! leaves no conflict: a minimal hitting set of the conflicts (Reiter,
//! 1987). Everything can be doubted, a claim of the model where something
//! says that very claim is false: a run, a review, another statement. A
//! claim suspected only through a promise above it that failed is held.
//! A statement several suspects make, a tie and the review of it say, is
//! one mistake: it is wrong for all of them at once. Diagnoses come
//! fewest mistakes first, then by the most trusted kind each drops: what
//! only the model assumed, then measurements, reviews, the rules explain
//! wrote, and proofs last; and then the one with the link nearest the
//! promise that failed.
//!
//! Conflicts that share no suspect are apart: each group's diagnoses are
//! found on their own, and a diagnosis of all is one of each group's.

use crate::catalogue::{Finding, B001, B002, B003};
use crate::evidence;
use crate::explain::{Explanation, Source};
use crate::judgement::{Prop, Taking};
use crate::model::{self, Index, Item, Model, Path};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};

/// How far blame looks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// The diagnoses given, at most. Default 10.
    pub diagnoses: usize,
    /// The sets of suspects tried, at most, for each group of conflicts
    /// that share suspects. Default 100,000.
    pub tries: usize,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            diagnoses: 10,
            tries: 100_000,
        }
    }
}

/// What can be doubted: one measurement or one review of the ledger,
/// with all it says, or one taking of the model's own or of a check.
// A taking holds a value, a variant's among them: large beside an index.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Suspect {
    Measurement(usize),
    Review(usize),
    Taking(Taking),
}

/// What dropped together leaves no conflict: the suspects, and every
/// taking they make.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Diagnosis {
    pub suspects: BTreeSet<Suspect>,
    pub drop: BTreeSet<Taking>,
    /// How many links lie between a promise found false and the nearest
    /// link it drops, 0 its own; `None` when it drops no link.
    pub away: Option<usize>,
}

/// What blame gives.
#[derive(Clone, Debug, Default)]
pub struct Blame {
    /// Each conflict: suspects that cannot all hold, none holding another.
    pub conflicts: Vec<BTreeSet<Suspect>>,
    /// The diagnoses, first the most likely.
    pub diagnoses: Vec<Diagnosis>,
    /// Whether every smallest diagnosis is here.
    pub complete: bool,
    pub findings: Vec<Finding>,
}

/// The suspect a taking is part of.
pub fn suspect(explanation: &Explanation, t: &Taking) -> Suspect {
    match explanation.sources.get(t) {
        Some(Source::Measurement(i)) => Suspect::Measurement(*i),
        Some(Source::Review(i)) => Suspect::Review(*i),
        _ => Suspect::Taking(t.clone()),
    }
}

/// The kind of a suspect, in the order blame doubts them: what only the
/// model says first, with what is assumed of the world and the links no one reviewed, then measurements, reviews, the rules explain
/// wrote, and the proofs the checker took or Verus gave, and what Mitra compiled, last. A diagnosis is ranked by
/// the most trusted kind it drops, then the next.
pub fn kind(explanation: &Explanation, s: &Suspect) -> u8 {
    match s {
        Suspect::Measurement(_) => 1,
        Suspect::Review(_) => 2,
        Suspect::Taking(t) => match explanation.sources.get(t) {
            Some(Source::Model | Source::World | Source::Link | Source::Path(_) | Source::Shows | Source::Lent) | None => 0,
            Some(Source::Measurement(_) | Source::Ruling(_)) => 1,
            Some(Source::Review(_)) => 2,
            Some(Source::Written) => 3,
            Some(Source::Proof | Source::Named | Source::Prover(_) | Source::Compiler(_)) => 4,
        },
    }
}

/// The mistakes `suspects` come to: those that make one same statement,
/// a tie and its review or two runs that saw the same, are one.
pub fn mistakes<'s>(explanation: &Explanation, suspects: &'s BTreeSet<Suspect>) -> Vec<BTreeSet<&'s Suspect>> {
    let mut out: Vec<(BTreeSet<(&Prop, bool)>, BTreeSet<&Suspect>)> = Vec::new();
    for s in suspects {
        let mut one = (said(explanation, s), BTreeSet::from([s]));
        let mut apart = Vec::new();
        for (says, of) in out {
            match says.is_disjoint(&one.0) {
                true => apart.push((says, of)),
                false => {
                    one.0.extend(says);
                    one.1.extend(of);
                }
            }
        }
        apart.push(one);
        out = apart;
    }
    out.into_iter().map(|(_, of)| of).collect()
}

/// What a suspect says: each proposition it takes, and whether true.
fn said<'e>(explanation: &'e Explanation, s: &Suspect) -> BTreeSet<(&'e Prop, bool)> {
    let of = |t: &&Taking| match s {
        Suspect::Taking(one) => *t == one,
        _ => suspect(explanation, t) == *s,
    };
    explanation.sources.keys().filter(of).map(|t| (&t.prop, t.value)).collect()
}

/// Whether something says `p` itself is false, or a piece it rests on: not
/// only a promise above it that failed, whose `links` lead down to it,
/// nor the model denying what it states.
fn found_false(explanation: &Explanation, links: &BTreeSet<Prop>, p: &Prop) -> bool {
    let found = explanation.opinions.get(p);
    let denied = |t: &Taking| t.prop == *p && explanation.sources.get(t) == Some(&Source::Model);
    let says = |r: &BTreeSet<Taking>| !r.iter().all(denied) && r.iter().all(|t| !links.contains(&t.prop));
    found.is_some_and(|o| o.rests_against().iter().any(says))
}

/// Each link of the model, with how many links lie between it and a
/// promise found false: 0 when it is that promise's own.
fn away(index: &Index, explanation: &Explanation, every: &BTreeSet<Prop>) -> BTreeMap<Prop, usize> {
    let links: BTreeMap<&Path, Vec<(Prop, Vec<Path>)>> = index
        .items
        .keys()
        .map(|at| (at, evidence::links(index, at).into_iter().filter_map(|list| Some((model::link(index, at, &list)?, list))).collect()))
        .collect();
    let mut todo: VecDeque<(&Path, usize)> = links
        .iter()
        .filter(|(at, _)| found_false(explanation, every, &Prop::Named(at.to_string())))
        .map(|(at, _)| (*at, 0))
        .collect();
    let mut out = BTreeMap::new();
    while let Some((at, far)) = todo.pop_front() {
        for (link, list) in links.get(at).into_iter().flatten() {
            if out.contains_key(link) {
                continue;
            }
            out.insert(link.clone(), far);
            todo.extend(list.iter().map(|p| (p, far + 1)));
        }
    }
    out
}

/// Blame the evidence: what to drop so that nothing conflicts.
pub fn blame(model: &Model, explanation: &Explanation, settings: &Settings) -> Blame {
    let index = Index::of(model);
    let links: BTreeSet<Prop> = index
        .items
        .keys()
        .flat_map(|at| evidence::links(&index, at).into_iter().map(|list| model::link(&index, at, &list)).collect::<Vec<_>>())
        .flatten()
        .collect();
    // What is held: a claim of the model nothing says is false itself.
    let fixed = |t: &Taking| {
        !found_false(explanation, &links, &t.prop)
            && explanation.sources.get(t) == Some(&Source::Model)
            && matches!(&t.prop, Prop::Named(n) if is_claim(&index, n))
    };
    let mut findings = Vec::new();
    let mut found: BTreeSet<BTreeSet<Suspect>> = BTreeSet::new();
    for (prop, opinion) in &explanation.opinions {
        for r_for in opinion.rests_for() {
            for r_against in opinion.rests_against() {
                let conflict: BTreeSet<Suspect> = r_for
                    .iter()
                    .chain(r_against)
                    .filter(|t| !fixed(t))
                    .map(|t| suspect(explanation, t))
                    .collect();
                if conflict.is_empty() {
                    findings.push(Finding {
                        code: B001,
                        at: Path::to(&["explain"]),
                        message: format!(
                            "`{}` is both true and false from the model's claims alone: no evidence can be blamed (agree should say where)",
                            crate::print::print_prop(prop)
                        ),
                    });
                    continue;
                }
                found.insert(conflict);
            }
        }
    }
    let conflicts = restated(&index, explanation, smallest(found));
    let far = away(&index, explanation, &links);
    // The nearest link `d` drops; past every one when it drops none.
    let nearest = |d: &BTreeSet<Suspect>| d.iter().flat_map(|s| said(explanation, s)).filter_map(|(p, _)| far.get(p)).min().copied();
    let rank = |d: &BTreeSet<Suspect>| {
        // One mistake is as trusted as its most trusted suspect.
        let mistakes = mistakes(explanation, d);
        let mut kinds: Vec<u8> = mistakes.iter().filter_map(|m| m.iter().map(|s| kind(explanation, s)).max()).collect();
        kinds.sort_unstable_by(|a, b| b.cmp(a));
        (mistakes.len(), kinds, nearest(d).unwrap_or(usize::MAX), d.clone())
    };
    let (diagnoses, complete) = hitting_sets(&conflicts, settings, &rank);
    if !complete {
        findings.push(Finding {
            code: B002,
            at: Path::to(&["blame"]),
            message: format!(
                "the first {} diagnoses only: more may exist (`Settings::diagnoses`, `Settings::tries`)",
                diagnoses.len()
            ),
        });
    }
    findings.sort();
    findings.dedup();
    let diagnoses: Vec<Diagnosis> = diagnoses
        .into_iter()
        .map(|suspects| {
            let drop = explanation
                .sources
                .keys()
                .filter(|t| suspects.contains(&suspect(explanation, t)))
                .cloned()
                .collect();
            let away = nearest(&suspects);
            Diagnosis { suspects, drop, away }
        })
        .collect();
    // A proof by cases read one taking a point: a diagnosis that drops it
    // and not the others that say the same there may leave the all.
    let mut outlived = BTreeSet::new();
    for d in &diagnoses {
        for t in &d.drop {
            let Some(others) = explanation.alike.get(t) else {
                continue;
            };
            let kept: Vec<String> = others
                .iter()
                .filter(|o| !d.drop.contains(*o))
                .map(|o| format!("`{}` by {}", crate::print::print_prop(&o.prop), o.by))
                .collect();
            if !kept.is_empty() && outlived.insert(t.clone()) {
                findings.push(Finding {
                    code: B003,
                    at: Path::to(&["blame"]),
                    message: format!(
                        "a proof by cases read `{}` by {} at its point, where {} says the same: a diagnosis that drops the first alone may leave the all, and its conflict, standing",
                        crate::print::print_prop(&t.prop),
                        t.by,
                        kept.join(", ")
                    ),
                });
            }
        }
    }
    findings.sort();
    findings.dedup();
    Blame {
        conflicts,
        diagnoses,
        complete,
        findings,
    }
}

/// `name` is the path of a claim.
fn is_claim(index: &Index, name: &str) -> bool {
    matches!(index.items.get(&index.path_of(name)), Some(Item::Claim))
}

/// These conflicts without those a test of an `evals` block says twice.
/// The model runs the test, so that it holds is no more than that the code
/// does what the model does. A run that says it fails is already against
/// the ties: the test's own statement is no second mistake.
fn restated(index: &Index, explanation: &Explanation, conflicts: Vec<BTreeSet<Suspect>>) -> Vec<BTreeSet<Suspect>> {
    let test = |s: &Suspect| matches!(s, Suspect::Taking(t) if explanation.sources.get(t) == Some(&Source::Model)
        && matches!(&t.prop, Prop::Named(n) if matches!(index.items.get(&index.path_of(n)), Some(Item::Test))));
    let runs = |c: &BTreeSet<Suspect>| c.iter().filter(|s| matches!(s, Suspect::Measurement(_))).cloned().collect::<BTreeSet<_>>();
    let of_ties: BTreeSet<Suspect> = conflicts.iter().filter(|c| !c.iter().any(test)).flat_map(runs).collect();
    let twice = |c: &BTreeSet<Suspect>| c.iter().any(test) && !runs(c).is_empty() && runs(c).is_subset(&of_ties);
    conflicts.into_iter().filter(|c| !twice(c)).collect()
}

/// Only the smallest: every set that holds another goes.
fn smallest(sets: BTreeSet<BTreeSet<Suspect>>) -> Vec<BTreeSet<Suspect>> {
    let mut all: Vec<BTreeSet<Suspect>> = sets.into_iter().collect();
    all.sort_by_key(BTreeSet::len);
    let mut kept: Vec<BTreeSet<Suspect>> = Vec::new();
    for s in all {
        if !kept.iter().any(|k| k.is_subset(&s)) {
            kept.push(s);
        }
    }
    kept
}

/// The smallest sets that meet every conflict, ranked by `rank`, up to
/// `settings.diagnoses`, and whether none was left out. Conflicts that
/// share no suspect are apart: each group's are found on their own,
/// breadth first, and the first of all are taken one of each group's,
/// best first.
fn hitting_sets<K: Ord>(
    conflicts: &[BTreeSet<Suspect>],
    settings: &Settings,
    rank: &impl Fn(&BTreeSet<Suspect>) -> K,
) -> (Vec<BTreeSet<Suspect>>, bool) {
    if conflicts.is_empty() {
        return (vec![], true);
    }
    if settings.diagnoses == 0 {
        return (vec![], false);
    }
    // Groups of conflicts that share suspects.
    let mut groups: Vec<(BTreeSet<Suspect>, Vec<BTreeSet<Suspect>>)> = Vec::new();
    for c in conflicts {
        let (mut suspects, mut members) = (c.clone(), vec![c.clone()]);
        let mut apart = Vec::new();
        for (s, m) in groups {
            match s.is_disjoint(&suspects) {
                true => apart.push((s, m)),
                false => {
                    suspects.extend(s);
                    members.extend(m);
                }
            }
        }
        apart.push((suspects, members));
        groups = apart;
    }
    let mut complete = true;
    let mut each: Vec<Vec<BTreeSet<Suspect>>> = Vec::new();
    for (_, members) in &groups {
        let (mut found, whole) = group_hitting_sets(members, settings);
        complete &= whole;
        if found.is_empty() {
            return (vec![], false);
        }
        found.sort_by_cached_key(|d| rank(d));
        each.push(found);
    }
    // One of each group's, best first: the next best moves one group on.
    let union = |at: &[usize]| -> BTreeSet<Suspect> {
        at.iter()
            .zip(&each)
            .flat_map(|(i, found)| found[*i].iter().cloned())
            .collect()
    };
    let mut heap = BinaryHeap::new();
    let mut queued: BTreeSet<Vec<usize>> = BTreeSet::new();
    let start = vec![0; each.len()];
    heap.push(Reverse((rank(&union(&start)), start.clone())));
    queued.insert(start);
    let mut diagnoses = Vec::new();
    while let Some(Reverse((_, at))) = heap.pop() {
        if diagnoses.len() == settings.diagnoses {
            complete = false;
            break;
        }
        diagnoses.push(union(&at));
        for g in 0..at.len() {
            let mut next = at.clone();
            next[g] += 1;
            if next[g] < each[g].len() && queued.insert(next.clone()) {
                heap.push(Reverse((rank(&union(&next)), next)));
            }
        }
    }
    (diagnoses, complete)
}

/// The smallest sets that meet every conflict of one group, breadth
/// first (Reiter's tree): up to `settings.diagnoses`, trying at most
/// `settings.tries` sets, each set queued counting as tried. Whether
/// none was left out: blame looks for one more to know.
fn group_hitting_sets(
    conflicts: &[BTreeSet<Suspect>],
    settings: &Settings,
) -> (Vec<BTreeSet<Suspect>>, bool) {
    let mut found: Vec<BTreeSet<Suspect>> = Vec::new();
    let mut seen: BTreeSet<BTreeSet<Suspect>> = BTreeSet::new();
    let mut todo: VecDeque<BTreeSet<Suspect>> = VecDeque::from([BTreeSet::new()]);
    let mut tries = 1usize;
    while let Some(set) = todo.pop_front() {
        if found.iter().any(|d| d.is_subset(&set)) {
            continue;
        }
        match conflicts.iter().find(|c| c.is_disjoint(&set)) {
            None => {
                if found.len() == settings.diagnoses {
                    // One more than asked for: there are more.
                    return (found, false);
                }
                found.push(set);
            }
            Some(c) => {
                for t in c {
                    let mut next = set.clone();
                    next.insert(t.clone());
                    if seen.contains(&next) {
                        continue;
                    }
                    if tries >= settings.tries {
                        return (found, false);
                    }
                    tries += 1;
                    seen.insert(next.clone());
                    todo.push_back(next);
                }
            }
        }
    }
    (found, true)
}
