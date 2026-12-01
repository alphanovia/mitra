//! What an agent is told for one turn (see briefing.mitra).

use crate::registry::{Freedom, Prompt, Turn};
use crate::tools::run::tail;
use crate::vocabulary::{Brief, Diagnostics, Focus, Mode, Model, ModelDiff, Reviews, TestReport};

pub struct Briefing;

/// How many lines of each long text a brief keeps. A setting would be
/// the place if a harness needs more (performance later).
const KEEP: usize = 80;

/// The line a review ends with, that the factory reads its verdict from.
pub const VERDICT: &str = "VERDICT:";
/// The line any turn may end with, that its commit is named by.
pub const SUMMARY: &str = "SUMMARY:";

/// What an agent may change, in words.
fn freedom(may: Freedom) -> String {
    let yes_no = |b: bool| if b { "may" } else { "may not" };
    let mut s = format!(
        "You {} change the code, {} change the tests, {} change the model (its .mitra files and mitra.toml).",
        yes_no(may.code),
        yes_no(may.tests),
        yes_no(may.model)
    );
    if may.model {
        s.push_str(" Change the model where it is wrong or unclear, as you would the code: a change Mitra can read is kept. It is compared with the requested model at the end, every promise dropped or reworded listed, and a review judges it: say in your answer why you changed it. Never weaken a promise only to meet the goal.");
    } else {
        s.push_str(" A model change is not kept: it is set aside as a proposal for whoever judges the output, and the rest of your turn is judged without it. Say in your answer what you would change in the model, and why.");
    }
    s.push_str(" Change nothing outside the build's folder and the model: such a turn is thrown away.");
    if may.git {
        s.push_str(" Commit your work yourself.");
    } else {
        s.push_str(" Do not commit: the factory commits for you.");
    }
    s
}

impl Briefing {
    // mitra: implements Briefing::make
    #[allow(clippy::too_many_arguments)]
    pub fn make(p: &Prompt, k: Turn, may: Freedom, f: &Focus, mode: Mode, m: &Model, d: &ModelDiff, ours: &ModelDiff, why: &Diagnostics, tests: &TestReport, rv: &Reviews) -> Brief {
        let mut b = String::new();
        b.push_str(&p.0);
        b.push_str(&format!("\n\n# This turn: {k:?}\n"));
        b.push_str(&format!("Mode: {mode:?}. The model starts at `{}`.\n", m.entry));
        b.push_str(&format!("\n## What you may change\n{}\n", freedom(may)));
        let all = m.files.keys().filter(|p| p.ends_with(".mitra")).count();
        if f.0.len() < all {
            b.push_str(&format!(
                "\n## This step builds\nOnly these parts of the model, which use nothing the steps after build: {}. Leave the rest for later steps.\n",
                f.0.join(", ")
            ));
        }
        if !d.0.trim().is_empty() {
            b.push_str(&format!("\n## What changed in the model\n{}\n", tail(&d.0, KEEP)));
        }
        if !ours.0.trim().is_empty() {
            let judge = if k == Turn::Review { " Judge it too: a fix of the model is welcome, a promise weakened only to meet the goal is not." } else { "" };
            b.push_str(&format!("\n## How this run changed the model\n{}{judge}\n", tail(&ours.0, KEEP)));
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
        b.push_str("\n## How to end\n");
        if k == Turn::Review {
            b.push_str(&format!(
                "End your answer with one line: `{VERDICT} approved` if the code does what the model asks and you found nothing to fix, else `{VERDICT} changes needed`.\n"
            ));
        } else {
            b.push_str(&format!("End your answer with one line, `{SUMMARY} ` and what you changed, in a few words: it names the commit.\n"));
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
        let m = Model { files: [("src/a.mitra".to_string(), vec![]), ("src/m.mitra".to_string(), vec![])].into(), entry: "src/m.mitra".into() };
        let tests = TestReport { run: 2, failed: 1, passed: vec![], said: Diagnostics("test adds ... FAILED".into()) };
        let may = Freedom { model: false, code: true, tests: true, git: false };
        let b = Briefing::make(&Prompt("Fix it.".into()), Turn::Fix, may, &Focus(vec!["src/a.mitra".into()]), Mode::Scratch, &m, &ModelDiff::default(),
            &ModelDiff::default(), &Diagnostics("unsupported Adder::adds".into()), &tests, &Reviews("add overflows".into()));
        assert!(b.0.starts_with("Fix it."));
        assert!(b.0.contains("unsupported Adder::adds"));
        assert!(b.0.contains("test adds ... FAILED"));
        assert!(b.0.contains("add overflows"));
        assert!(b.0.contains("may not change the model") && b.0.contains("set aside as a proposal"), "{}", b.0);
        assert!(b.0.contains("This step builds") && b.0.contains("src/a.mitra"));
        assert!(b.0.contains(SUMMARY));
        let ours = ModelDiff("-        claim up: y >= x;".into());
        let r = Briefing::make(&Prompt("Review.".into()), Turn::Review, may, &Focus(vec!["src/a.mitra".into(), "src/m.mitra".into()]), Mode::Scratch, &m,
            &ModelDiff::default(), &ours, &Diagnostics::default(), &tests, &Reviews::default());
        assert!(r.0.contains("VERDICT: approved") && !r.0.contains("This step builds"));
        assert!(r.0.contains("How this run changed the model") && r.0.contains("claim up: y >= x") && r.0.contains("Judge it too"), "{}", r.0);
    }
}
