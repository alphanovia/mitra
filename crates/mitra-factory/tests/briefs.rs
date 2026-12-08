//! What each session is told, for the evaluation `Briefs` of
//! src/briefs.mitra: the real factory (real git, cargo and mitra, on the
//! toy counter) run once for each scenario of briefs.cases, its sessions
//! scripted, and every brief they got kept: one entry a brief, cut into
//! its headings and lines, beside what the session should have been told.

mod toy;

use mitra_factory::build::{checks, Cargo};
use mitra_factory::coder::{Harness, HarnessCoder, Said, Script};
use mitra_factory::factory::{Agent, Agents, Factory};
use mitra_factory::git::GitCli;
use mitra_factory::machine::Host;
use mitra_factory::mitra::MitraCli;
use mitra_factory::run::scratch;
use mitra_factory::vocabulary as v;
use std::path::Path;
use std::rc::Rc;
use toy::*;

#[derive(Clone, Debug, PartialEq, mitra::Parse)]
struct Case {
    name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, mitra::Observe)]
enum Role {
    Intuition,
    Search,
    Compress,
}

// mitra: implements Briefs
#[derive(Clone, Debug, PartialEq, mitra::Observe)]
struct Briefs {
    scenario: String,
    role: Role,
    cycle: i64,
    headings: Vec<String>,
    lines: Vec<String>,
    ask: String,
    focus: String,
    changed: Vec<String>,
    blocking: Vec<String>,
    advice: Vec<String>,
    asked: Vec<String>,
}

const ASK: &str = "Build it in Rust.";

fn said(text: &str) -> Result<Said, v::Log> {
    Ok(Said { text: text.into(), tokens: 100 })
}

/// A scenario: the scripts, and per cycle the focus Intuition gives and
/// the files the search writes.
fn scripts(name: &str) -> ([Script; 3], Vec<(String, Vec<String>)>) {
    let r = [Script::new(), Script::new(), Script::new()];
    let lib = LIB.replace("MITRA:", "mitra:");
    let cycles: Vec<(String, Vec<String>)> = match name {
        // Build the counter in cycle 1, then say done.
        "build" => {
            r[0].then(|_, _| said("SUMMARY: nothing built\nVERDICT: go on\nFOCUS: build the counter"));
            r[1].then(move |dir, _| {
                put(dir, "Cargo.toml", CARGO);
                put(dir, "src/lib.rs", &lib);
                said("SUMMARY: the counter")
            });
            r[0].then(|_, _| said("SUMMARY: built\nVERDICT: done\nFOCUS: none"));
            vec![("build the counter".into(), vec!["Cargo.toml".into(), "src/lib.rs".into()]), ("none".into(), vec![])]
        }
        // A failing test in cycle 1, fixed in cycle 2: the briefs carry
        // what the tests and Mitra said.
        "failing" => {
            let bad = lib.replace("assert_eq!(c(1, 2).to_string(), \"1/2\")", "assert_eq!(c(1, 2).to_string(), \"2/1\")");
            r[0].then(|_, _| said("SUMMARY: nothing built\nVERDICT: go on\nFOCUS: build the counter"));
            r[1].then(move |dir, _| {
                put(dir, "Cargo.toml", CARGO);
                put(dir, "src/lib.rs", &bad);
                said("SUMMARY: the counter, a test wrong")
            });
            r[0].then(|_, _| said("SUMMARY: a test fails\nVERDICT: go on\nFOCUS: fix prints_count_over_limit"));
            r[1].then(move |dir, _| {
                put(dir, "src/lib.rs", &lib);
                said("SUMMARY: fixed the test")
            });
            vec![
                ("build the counter".into(), vec!["Cargo.toml".into(), "src/lib.rs".into()]),
                ("fix prints_count_over_limit".into(), vec!["src/lib.rs".into()]),
            ]
        }
        // The counter's model with an evaluation no test of the system
        // runs yet: Mitra asks for it (X022), and the brief passes it on.
        "evaluated" => {
            r[0].then(|_, _| said("SUMMARY: nothing built\nVERDICT: go on\nFOCUS: build the counter"));
            r[1].then(move |dir, _| {
                put(dir, "Cargo.toml", CARGO);
                put(dir, "src/lib.rs", &lib);
                said("SUMMARY: the counter")
            });
            vec![("build the counter".into(), vec!["Cargo.toml".into(), "src/lib.rs".into()]), (String::new(), vec![])]
        }
        other => panic!("no scenario `{other}`"),
    };
    (r, cycles)
}

/// The toy's model, and for `evaluated` an evaluation added to it.
fn model(name: &str) -> v::Model {
    let mut m = counter();
    if name == "evaluated" {
        let text = String::from_utf8(m.files["model.mitra"].clone()).unwrap() + EVALUATION;
        m.files.insert("model.mitra".into(), text.into_bytes());
    }
    m
}

const EVALUATION: &str = "
// Counting from a few starts: never past the limit.
evaluation Counts {
    record { c: Counter } from [Counts { c: Counter { count: 0, limit: 2 } }, Counts { c: Counter { count: 2, limit: 2 } }];
    test capped(self) -> ok: bool { self.c.inc().count <= self.c.limit }
}
";

/// The ask codes (`X012`, `R004`, …) in a text.
fn codes(text: &str) -> Vec<String> {
    let b = text.as_bytes();
    let mut out: Vec<String> = vec![];
    for i in 0..b.len().saturating_sub(3) {
        let start = i == 0 || !b[i - 1].is_ascii_alphanumeric();
        if start && b[i].is_ascii_uppercase() && b[i + 1..i + 4].iter().all(u8::is_ascii_digit) && b.get(i + 4).map_or(true, |c| !c.is_ascii_alphanumeric()) {
            let c = text[i..i + 4].to_string();
            if !out.contains(&c) {
                out.push(c);
            }
        }
    }
    out
}

/// The lines of a brief's section: after its heading, up to the next
/// heading of its level or above.
fn section<'t>(lines: &[&'t str], heading: &str) -> Vec<&'t str> {
    let Some(i) = lines.iter().position(|l| l.trim() == heading) else { return vec![] };
    lines[i + 1..].iter().take_while(|l| !(l.starts_with("## ") || l.starts_with("# "))).copied().collect()
}

fn entry(scenario: &str, role: Role, cycle: usize, brief: &v::Brief, plan: &[(String, Vec<String>)]) -> Briefs {
    let lines: Vec<&str> = brief.0.lines().collect();
    let guide = section(&lines, "## Mitra's asks: what blocks done, what is advice").join("\n");
    let (blocking, advice) = guide.split_once("Everything else").unwrap_or((&guide, ""));
    let found = section(&lines, "### What Mitra found, and every ask");
    let asked = codes(&found.iter().filter(|l| l.starts_with("ask[")).map(|l| &l[4..8]).collect::<Vec<_>>().join(" "));
    let focus = match role {
        Role::Intuition => String::new(),
        _ => plan.get(cycle - 1).map(|p| p.0.clone()).unwrap_or_default(),
    };
    let changed = match role {
        Role::Compress => plan.get(cycle - 1).map(|p| p.1.clone()).unwrap_or_default(),
        _ => vec![],
    };
    Briefs {
        scenario: scenario.into(),
        role,
        cycle: cycle as i64,
        headings: lines.iter().filter(|l| l.starts_with('#')).map(|l| l.trim().to_string()).collect(),
        lines: lines.iter().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect(),
        ask: ASK.into(),
        focus,
        changed,
        blocking: codes(blocking),
        advice: codes(advice),
        asked,
    }
}

/// The factory run once for the scenario; every brief its sessions got.
fn told(c: &Case) -> Vec<Briefs> {
    let (repo, at) = origin();
    let (roles, plan) = scripts(&c.name);
    let agent = |s: &Script| Agent { coder: Rc::new(HarnessCoder { harness: Harness::Script(s.clone()) }), prompt: v::Prompt("You are careful.".into()) };
    let f = Factory {
        folder: v::Folder { path: scratch("work"), repository: repo.to_string_lossy().into_owned(), model_root: String::new(), build_root: String::new() },
        agents: Agents { intuition: agent(&roles[0]), search: agent(&roles[1]), compress: agent(&roles[2]) },
        budget: v::Budget { cycles: plan.len() as i64, tokens: 1_000_000, seconds: 3600, stall: 5 },
        git: Box::new(GitCli),
        mitra: Box::new(MitraCli { program: mitra() }),
        build: Box::new(Cargo { checks: checks() }),
        machine: Box::new(Host { mitra: mitra(), checks: checks() }),
    };
    let q = v::Request { model: model(&c.name), ask: v::Prompt(ASK.into()), at, output: v::Location("factory/counter".into()) };
    let _ = f.run(&q);
    let mut out = vec![];
    for (role, s) in [Role::Intuition, Role::Search, Role::Compress].into_iter().zip(&roles) {
        for (k, b) in s.briefs().iter().enumerate() {
            out.push(entry(&c.name, role, k + 1, b, &plan));
        }
    }
    out
}

/// Runs the factory once for each scenario of the file, in order.
// mitra: implements Briefs::from
fn run_briefs(place: &str) -> Vec<Briefs> {
    mitra::entries::<Case>(place).iter().flat_map(told).collect()
}

#[test]
fn briefs_read() {
    assert!(Path::new("briefs.cases").exists(), "the tests run from the crate's folder");
    let briefs = run_briefs("briefs.cases");
    for b in &briefs {
        println!("{} {:?} {}: {} headings, focus {:?}, changed {:?}, blocking {:?}, advice {:?}, asked {:?}", b.scenario, b.role, b.cycle, b.headings.len(), b.focus, b.changed, b.blocking, b.advice, b.asked);
    }
    // The one run of the reader, printed as its row.
    mitra::row("run_briefs", &mitra::Inputs::inputs(&("briefs.cases",)), &briefs);
}
