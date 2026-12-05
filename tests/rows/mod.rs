//! What a test saw, as the model writes it: `mitra: row Part::f (args) ->
//! value`, the line Mitra reads to know what a test measures. Records the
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

macro_rules! opaque {
    ($($t:ident),*) => {$(
        impl Shown for $t {
            fn shown(&self) -> String {
                concat!(stringify!($t), " { .. }").to_string()
            }
        }
    )*};
}
opaque!(Model, Tree, Revision, Location, Folder, Branch, Prompt, Promise, Diff, Focus, Log, Brief);

/// A harness: an environment the model leaves opaque.
#[derive(Clone)]
pub struct Coder;
opaque!(Coder);

impl<T: Shown + ?Sized> Shown for &T {
    fn shown(&self) -> String {
        (**self).shown()
    }
}

impl Shown for i64 {
    fn shown(&self) -> String {
        self.to_string()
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

impl<T: Shown, E: Shown> Shown for Result<T, E> {
    fn shown(&self) -> String {
        match self {
            Ok(x) => format!("Result::Ok({})", x.shown()),
            Err(e) => format!("Result::Err({})", e.shown()),
        }
    }
}

impl<T: Shown> Shown for Vec<T> {
    fn shown(&self) -> String {
        format!("[{}]", self.iter().map(Shown::shown).collect::<Vec<_>>().join(", "))
    }
}

impl<T: Shown> Shown for [T] {
    fn shown(&self) -> String {
        format!("[{}]", self.iter().map(Shown::shown).collect::<Vec<_>>().join(", "))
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

impl Shown for Request {
    fn shown(&self) -> String {
        format!("Request {{ model: {}, ask: {}, at: {}, output: {} }}", self.model.shown(), self.ask.shown(), self.at.shown(), self.output.shown())
    }
}

impl Shown for Session {
    fn shown(&self) -> String {
        format!(
            "Session {{ model: Model {{ .. }}, tree: Tree {{ .. }}, done: {}, focus: Focus {{ .. }}, summary: Log {{ .. }}, spent: {} }}",
            self.done,
            self.spent.shown()
        )
    }
}

impl Shown for Fault {
    fn shown(&self) -> String {
        format!("Fault {{ said: Log {{ .. }}, spent: {} }}", self.spent.shown())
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

impl Shown for Report {
    fn shown(&self) -> String {
        format!(
            "Report {{ stop: {}, cycles: {}, spent: {}, tests: {}, tally: {}, input: Model {{ .. }}, output: Model {{ .. }}, change: Diff {{ .. }}, lost: {}, log: Log {{ .. }} }}",
            self.stop.shown(),
            self.cycles,
            self.spent.shown(),
            self.tests.shown(),
            self.tally.shown(),
            self.lost.shown()
        )
    }
}

impl Shown for Delivery {
    fn shown(&self) -> String {
        format!("Delivery {{ branch: Branch {{ .. }}, report: {} }}", self.report.shown())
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
