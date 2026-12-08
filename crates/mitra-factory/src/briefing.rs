//! What each session is told (see world.mitra).

use crate::coder::{FOCUS, SUMMARY, VERDICT};
use crate::mitra::STORE;
use crate::run::{join, tail};
use crate::vocabulary::{Brief, Diff, Focus, Folder, Prompt, Run};

// mitra: implements Briefing
pub struct Briefing;

/// How many lines of each long text a brief keeps.
const KEEP: usize = 80;

/// The static checks, as the briefs name them.
const CHECKS: &str = "the format, the lints and the compiler's warnings";

/// The asks guide (Briefing::guided): what blocks done, and what is advice.
pub const GUIDE: &str = "
## Mitra's asks: what blocks done, what is advice
The run is done only when Intuition says so and all of these hold on what is committed. They block done; meet them first:
- every test passes, and some test ran;
- the static checks pass: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`;
- nothing is contradicted: no test tied to a promise fails (X015), no case the model breaks (X018), no measured row disagrees with the model;
- every end-to-end example of the model (the `examples` of an outer part) was run on the built program and gave its result (X021): write a test that runs it and prints its row;
- every test of the model's evaluations (a `test` in an `evaluation`) was run on the built program on every entry (X022, X023), and judges as the evaluation does (X024): write a test of the system tied `// mitra: implements Evaluation::test` that runs it on each entry against the real code and prints its verdict as a row (`mitra: row test (entry) -> true`), each real call the model leaves opaque printed before it as a given (`mitra: given Part::f (args) -> value`); entries in a file are one Mitra value a line; an evaluation whose entries the code reads (`fn from`) needs that code, tied `// mitra: implements Evaluation::from`, and a test that prints the row of its one run.
Everything else Mitra asks is advice, to take once nothing blocks: a link or words to review (X012), a case no run took (X017), a promise to claim (X019), an invariant to test over many inputs (X020), a test that measures nothing the model knows (R004). Assumed and unsupported do not block done.
";

/// What every session is told: the role, the ask, where things are, and
/// that the factory checks after it.
fn head(p: &Prompt, role: &str, ask: &Prompt, f: &Folder, w: &Run) -> String {
    let store = join(&f.model_root, STORE);
    format!(
        "{}\n\n# Your role: {role}\n\n## The ask\n{}\n\n## Where things are\nYou work in a git repository, at its root. The Mitra model starts at `{}`, its store of reviews is `{store}`. The build goes in `{}`: a Cargo crate, the factory's build. If the model's comments ask for another language or tool, build in Rust all the same and say so in your summary. Read the git log: each session before yours is a commit, its summary in the message. You remember nothing else.\n\nAfter you, the factory itself builds, runs the tests (`cargo test`) and the static checks ({}), asks Mitra (`mitra explain`, `mitra asks`) and commits what you left: do not commit. The model is a guide: the goal is a working, verified and validated program.\n{GUIDE}\n## The state\nTests: {} run, {} failed; static checks failed: {}.\nMitra: {} explained, {} assumed, {} contradicted, {} unsupported; end-to-end examples not measured: {}.\n",
        p.0,
        ask.0,
        join(&f.model_root, &w.model.entry),
        if f.build_root.is_empty() { "the root" } else { &f.build_root },
        CHECKS,
        w.tests.run,
        w.tests.failed,
        w.tests.lint,
        w.tally.explained,
        w.tally.assumed,
        w.tally.contradicted,
        w.tally.unsupported,
        w.tally.unmeasured,
    ) + &details(w)
}

fn details(w: &Run) -> String {
    let mut s = String::new();
    if w.tests.failed > 0 || w.tests.lint > 0 {
        s.push_str(&format!("\n### What the tests said\n{}\n", tail(&w.tests.said.text(), KEEP)));
    }
    if !w.tally.said.0.is_empty() {
        // The first lines: what is contradicted and found comes first.
        let lines: Vec<&str> = w.tally.said.0.iter().flat_map(|l| l.lines()).collect();
        let more = match lines.len().saturating_sub(KEEP * 2) {
            0 => String::new(),
            n => format!("\n({n} more lines: run `mitra asks` for them all)"),
        };
        s.push_str(&format!("\n### What Mitra found, and every ask\n{}{more}\n", lines[..lines.len().min(KEEP * 2)].join("\n")));
    }
    s
}

fn end(intuition: bool) -> String {
    let mut s = format!("\n## How to end\nEnd your answer with a line `{SUMMARY} ` and what you did, in a few words: it names the commit.");
    if intuition {
        s.push_str(&format!(" Then a line `{VERDICT} done` if the run is done, else `{VERDICT} go on`; then a line `{FOCUS} ` and where the next search should look: the one increment to build or fix to make."));
    }
    s.push('\n');
    s
}

impl Briefing {
    // mitra: implements Briefing::intuition
    pub fn intuition(p: &Prompt, ask: &Prompt, f: &Folder, w: &Run) -> Brief {
        let store = join(&f.model_root, STORE);
        let log = tail(&w.log.text(), 6);
        Brief(format!(
            "{}\n## The last cycle\n{}\n\n## What you do\nRead the model, the code and the state. You may review, in `{store}` and in the voice `agent:factory/intuition`, what you checked yourself: a tie against its code (`review Part::f holds by \"…\";`), a link against what it rests on (`review Part::ensure from holds by \"…\";`), a claim or an ensure against the code and the test that shows it (`… holds by \"…\" seeing \"test:name\";`), or `fails` where it does not hold; no review is needed for done. Change nothing else. Then judge: is the run done, and if not, where should the next search look?\n{}",
            head(p, "Intuition", ask, f, w),
            if log.is_empty() { "(none yet: the run starts)".to_string() } else { log },
            end(true)
        ))
    }

    // mitra: implements Briefing::search
    pub fn search(p: &Prompt, ask: &Prompt, focus: &Focus, f: &Folder, w: &Run) -> Brief {
        Brief(format!(
            "{}\n## Your focus\n{}\n\n## What you do\nWork on that focus: the code, its tests, and the model where it is wrong or unclear (say why in your summary). Tie the code to the model (`// mitra: implements Part::f` above an item, `// mitra: supports Part::ensure` above a test) and let the tests print what they saw (`mitra: row Part::f (args) -> value`). Write no review: Intuition does.\n{}",
            head(p, "Search", ask, f, w),
            if focus.0.trim().is_empty() { "None given: start where the model starts." } else { &focus.0 },
            end(false)
        ))
    }

    // mitra: implements Briefing::compress
    pub fn compress(p: &Prompt, ask: &Prompt, last: &Diff, f: &Folder, w: &Run) -> Brief {
        Brief(format!(
            "{}\n## What the last search changed\n{}\n\n## What you do\nMake the code and the model simpler: factor the code, say in the model only what matters (partial bodies, fewer and more general promises). A change that adds lines now to pay off later is welcome. Keep the tests passing and nothing less explained.\n{}",
            head(p, "Compress", ask, f, w),
            if last.0.trim().is_empty() { "(nothing)".to_string() } else { tail(&last.0, KEEP * 2) },
            end(false)
        ))
    }
}
