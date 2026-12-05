//! What a test saw, as the model writes it: `mitra: row Part::f (args) ->
//! value`, the line Mitra reads to know what a test measures. Fields the
//! model leaves opaque are written `Name { .. }`, as judge.mitra's
//! examples write `Log { .. }`.
#![allow(dead_code)]

use mitra_factory::factory::{Agent, Agents, Factory};
use mitra_factory::model::*;

/// A value in the model's words.
pub trait Shown {
    fn shown(&self) -> String;
}

/// Prints the row of `f` (`Part::f`) on `args`, giving `value`.
pub fn row(f: &str, args: &[&dyn Shown], value: &dyn Shown) {
    let args: Vec<String> = args.iter().map(|a| a.shown()).collect();
    println!("mitra: row {f} ({}) -> {}", args.join(", "), value.shown());
}

impl<T: Shown + ?Sized> Shown for &T {
    fn shown(&self) -> String {
        (**self).shown()
    }
}

impl Shown for bool {
    fn shown(&self) -> String {
        self.to_string()
    }
}

impl<T: Shown> Shown for Option<T> {
    fn shown(&self) -> String {
        match self {
            Some(x) => format!("Option::Some({})", x.shown()),
            None => "Option::None".into(),
        }
    }
}

impl Shown for Role {
    fn shown(&self) -> String {
        format!("Role::{self:?}")
    }
}

impl Shown for Failure {
    fn shown(&self) -> String {
        format!("Failure::{self:?}")
    }
}

impl Shown for Stop {
    fn shown(&self) -> String {
        match self {
            Stop::Failed(f) => format!("Stop::Failed({})", f.shown()),
            s => format!("Stop::{s:?}"),
        }
    }
}

impl Shown for Tests {
    fn shown(&self) -> String {
        format!("Tests {{ run: {}, failed: {}, said: Log {{ .. }}, .. }}", self.run, self.failed)
    }
}

impl Shown for Tally {
    fn shown(&self) -> String {
        format!(
            "Tally {{ explained: {}, assumed: {}, contradicted: {}, unsupported: {}, said: Log {{ .. }} }}",
            self.explained, self.assumed, self.contradicted, self.unsupported
        )
    }
}

impl Shown for Spent {
    fn shown(&self) -> String {
        format!("Spent {{ tokens: {}, seconds: {} }}", self.tokens, self.seconds)
    }
}

impl Shown for Budget {
    fn shown(&self) -> String {
        format!("Budget {{ cycles: {}, tokens: {}, seconds: {}, stall: {} }}", self.cycles, self.tokens, self.seconds, self.stall)
    }
}

impl Shown for Run {
    fn shown(&self) -> String {
        format!(
            "Run {{ model: Model {{ .. }}, tree: Tree {{ .. }}, tip: Revision {{ .. }}, tests: {}, tally: {}, size: {}, cycles: {}, stall: {}, spent: {}, focus: Focus {{ .. }}, last: Diff {{ .. }}, stop: {}, log: Log {{ .. }} }}",
            self.tests.shown(),
            self.tally.shown(),
            self.size,
            self.cycles,
            self.stall,
            self.spent.shown(),
            self.stop.shown()
        )
    }
}

impl Shown for Agent {
    fn shown(&self) -> String {
        "Agent { coder: Coder { .. }, prompt: Prompt { .. } }".into()
    }
}

impl Shown for Agents {
    fn shown(&self) -> String {
        format!("Agents {{ intuition: {}, search: {}, compress: {} }}", self.intuition.shown(), self.search.shown(), self.compress.shown())
    }
}

/// The factory's settings; its tools are its `..`.
impl Shown for Factory {
    fn shown(&self) -> String {
        format!("Factory {{ folder: Folder {{ .. }}, agents: {}, budget: {}, .. }}", self.agents.shown(), self.budget.shown())
    }
}
