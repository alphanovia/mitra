//! Structure: which promise rests on what, read once from the model's
//! links, with no evidence. A promise (an `ensure`) rests on the pieces
//! its `from` lists name; a require that names another part's promise
//! rests on that promise.
//!
//! A promise whose `from` is missing rests on nothing: it **dangles**
//! (M043). It is only its sentence, so nothing Mitra reads can hold or
//! break it, whatever is built on it. An environment's promise is held
//! to the same: the world cannot be proved, but what is promised of it
//! can be claimed on its functions, and measured on it.
//!
//! A function of a subject needs a body or a `where` body: how it works,
//! or what is so of what it gives. With neither the model says nothing of
//! it (M044), and Mitra can check no test or code against it. A function
//! of an environment may stand bare: a test gives its value, or runs it
//! live (the user's rule, 2026-12-23).
//!
//! Both are errors of their own kind: every name and type is right, so
//! the model can still be read, and `check` and `explain` go on with the
//! rest. That is why `check::check`, whose errors stop everything, does
//! not give it.

use crate::catalogue::{Error, M043, M044};
use crate::check::working;
use crate::model::{Index, Item, Kind, Model, Part, Path, Source};
use crate::strength::promises;
use std::collections::{BTreeMap, BTreeSet};

/// What each promise, and each require that names one, rests on.
struct Structure<'m> {
    index: Index<'m>,
    rests: BTreeMap<Path, BTreeSet<Path>>,
}

impl<'m> Structure<'m> {
    fn of(model: &'m Model) -> Structure<'m> {
        let mut rests = BTreeMap::new();
        for part in &model.parts {
            let at = Path::to(&[&part.name]);
            for e in &part.ensures {
                rests.insert(at.then(&e.name), e.from.iter().flatten().cloned().collect());
            }
            for r in &part.requires {
                if let Source::Ensure(promise) = &r.from {
                    rests.insert(at.then(&r.name), BTreeSet::from([promise.clone()]));
                }
            }
        }
        Structure { index: Index::of(model), rests }
    }

    /// The promises that stand on `at`, through any number of links.
    fn above(&self, at: &Path) -> usize {
        let mut found = BTreeSet::from([at]);
        let mut open = vec![at];
        while let Some(under) = open.pop() {
            for (user, on) in &self.rests {
                if on.contains(under) && found.insert(user) {
                    open.push(user);
                }
            }
        }
        found.iter().filter(|p| **p != at && matches!(self.index.items.get(p), Some(Item::Ensure(_)))).count()
    }
}

/// Every promise of the model (std's left out) that rests on nothing:
/// the error M043, which says how many others stand on it, and what
/// could give it.
pub fn dangling(model: &Model) -> Vec<Error> {
    let structure = Structure::of(model);
    promises(model, &structure.index)
        .into_iter()
        .filter(|at| structure.rests.get(at).is_none_or(BTreeSet::is_empty))
        .map(|at| {
            let part = model.parts.iter().find(|p| Path::to(&[&p.name]).then(at.names.last().map_or("", String::as_str)) == at);
            let stand = match structure.above(&at) {
                0 => String::new(),
                1 => "\n  = note: 1 promise stands on it".to_string(),
                n => format!("\n  = note: {n} promises stand on it"),
            };
            let message = format!("the promise `{at}` rests on nothing{stand}\n  = help: {}", part.map_or("", |p| help(model, p)));
            Error { code: M043, at, message }
        })
        .collect()
}

/// What makes the model incomplete: the promises that rest on nothing,
/// and the functions it says nothing of.
pub fn incomplete(model: &Model) -> Vec<Error> {
    dangling(model).into_iter().chain(unsaid(model)).collect()
}

/// Every function of a subject (std's left out) with no body and nothing
/// in a `where` body: the error M044. A method that fulfils a contract is
/// said by the laws of the contract.
pub fn unsaid(model: &Model) -> Vec<Error> {
    let mut out = vec![];
    for part in &model.parts {
        if part.kind != Kind::Subject || part.file.as_deref().is_some_and(|f| f.starts_with("std/")) {
            continue;
        }
        for f in &part.functions {
            // A `_` of a partial body is not a function written; a generic
            // one is read once, not at each type.
            let written = !f.name.contains('.') && !crate::generic::is_instance(&f.name);
            let law = |c: &str| model.contracts.iter().any(|k| k.name == c && !k.claims.is_empty());
            let lawful = part.implements.iter().any(|i| i.functions.contains(&f.name) && law(&i.contract));
            if written && f.body.is_none() && f.claims.is_empty() && f.facts.is_empty() && f.rules.is_empty() && !lawful {
                let at = Path::to(&[&part.name, &f.name]);
                let message = format!(
                    "the model says nothing of `{at}`: it has no body and no `where` body\n  = help: say how it works in a body, `{{ … }}`, or what is so of what it gives in `where {{ … }}`: a claim, or a fact"
                );
                out.push(Error { code: M044, at, message });
            }
        }
    }
    out
}

/// What can give a promise of `part`.
fn help(model: &Model, part: &Part) -> &'static str {
    match (part.kind, working(model, part)) {
        (Kind::Environment, _) => {
            "say what gives it, `from (…)`: claims on this environment's functions, which tests that call the real thing, or a replay of it, measure"
        }
        (Kind::Subject, false) => {
            "say what gives it, `from (…)`: a claim, a test of an `evals` block, or a promise of another part this one requires"
        }
        // A part holding parts has no claims of its own (M028, M029).
        (Kind::Subject, true) => {
            "say what gives it, `from (…)`: promises of its inner parts, a test of its `evals` block, or its own requires"
        }
    }
}
