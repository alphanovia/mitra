//! What an agent is told for one turn (see briefing.mitra).

use crate::registry::{Prompt, Turn};
use crate::tools::run::tail;
use crate::vocabulary::{Brief, Diagnostics, Mode, Model, ModelDiff, Reviews, TestReport};

pub struct Briefing;

/// How many lines of each long text a brief keeps. A setting would be
/// the place if a harness needs more (performance later).
const KEEP: usize = 80;

impl Briefing {
    // mitra: implements Briefing::make
    #[allow(clippy::too_many_arguments)]
    pub fn make(p: &Prompt, k: Turn, mode: Mode, m: &Model, d: &ModelDiff, why: &Diagnostics, tests: &TestReport, rv: &Reviews) -> Brief {
        let mut b = String::new();
        b.push_str(&p.0);
        b.push_str(&format!("\n\n# This turn: {k:?}\n"));
        b.push_str(&format!("Mode: {mode:?}. The model starts at `{}`.\n", m.entry));
        if !d.0.trim().is_empty() {
            b.push_str(&format!("\n## What changed in the model\n{}\n", tail(&d.0, KEEP)));
        }
        if !why.0.trim().is_empty() {
            b.push_str(&format!("\n## What Mitra says is not yet explained\n{}\n", tail(&why.0, KEEP)));
        }
        b.push_str(&format!("\n## Tests\n{} run, {} failed.\n", tests.run, tests.failed));
        if tests.failed > 0 {
            b.push_str(&format!("{}\n", tail(&tests.said.0, KEEP)));
        }
        if !rv.0.trim().is_empty() {
            b.push_str(&format!("\n## What the last review found\n{}\n", tail(&rv.0, KEEP)));
        }
        Brief(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // mitra: supports Briefing::told_why
    #[test]
    fn a_brief_tells_what_is_still_wrong() {
        let m = Model { files: Default::default(), entry: "src/m.mitra".into() };
        let tests = TestReport { run: 2, failed: 1, said: Diagnostics("test adds ... FAILED".into()) };
        let b = Briefing::make(&Prompt("Fix it.".into()), Turn::Fix, Mode::Scratch, &m, &ModelDiff::default(),
            &Diagnostics("unsupported Adder::adds".into()), &tests, &Reviews("add overflows".into()));
        assert!(b.0.starts_with("Fix it."));
        assert!(b.0.contains("unsupported Adder::adds"));
        assert!(b.0.contains("test adds ... FAILED"));
        assert!(b.0.contains("add overflows"));
    }
}
