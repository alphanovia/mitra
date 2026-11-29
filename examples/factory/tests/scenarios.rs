//! End to end, with the fake harness: each test makes a repository of its
//! own (a real git repository in the temporary folder), and runs the real
//! git, cargo and mitra on it. Only inference is faked.
//!
//! `mitra` is the one built at the repository's root
//! (`cargo build --release -p mitra-cli`), or the one FACTORY_MITRA names.

use factory::factory::{Factory, World};
use factory::registry::{Agent, Freedom, Prompt, Registry, Schedule, Tool, Turn};
use factory::tools::coder::{Coder, Fake, Harnesses, Worked};
use factory::tools::git::Git;
use factory::tools::mitra::Mitra;
use factory::tools::run::{run, scratch};
use factory::tools::tests::TestKit;
use factory::vocabulary::*;
use std::path::{Path, PathBuf};
use std::rc::Rc;

// ---- The project the factory builds: a gate that opens on two keys.

const MODEL: &str = r#"subject Gate {
    fn both(a: bool, b: bool) -> c: bool { a && b } where {
        claim only_both: c == (a && b);
    }
    ensure ands: "the gate opens only when both keys turn" from (both::only_both);
}
"#;

const CARGO: &str = "[package]\nname = \"gate\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n";

/// The code, with its tie and a test printing its rows for Mitra.
fn lib(body: &str) -> String {
    format!(
        "// mitra: implements Gate::both\npub fn both(a: bool, b: bool) -> bool {{ {body} }}\n\n#[cfg(test)]\nmod tests {{\n    // mitra: supports Gate::ands\n    #[test]\n    fn ands() {{\n        for (a, b) in [(true, true), (true, false), (false, true), (false, false)] {{\n            println!(\"mitra: row both ({{a}}, {{b}}) -> {{}}\", super::both(a, b));\n        }}\n        assert!(!super::both(true, false));\n    }}\n}}\n"
    )
}

fn mitra() -> String {
    let p = std::env::var("FACTORY_MITRA").map(PathBuf::from).unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/release/mitra"));
    assert!(p.exists(), "no mitra at {}: build it with `cargo build --release -p mitra-cli` at the repository's root", p.display());
    p.to_string_lossy().into_owned()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let mut all = vec!["-c", "user.name=test", "-c", "user.email=test@localhost"];
    all.extend(args);
    let r = run(dir, "git", &all);
    assert!(r.ok, "git {args:?}: {}", r.err);
    r.out.trim().to_string()
}

/// A repository holding these files, in one commit.
fn origin(files: &[(&str, &str)]) -> (PathBuf, Revision) {
    let dir = scratch("origin");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "--quiet", "-b", "main"]);
    for (p, text) in files {
        write(&dir, p, text);
    }
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "start"]);
    let at = git(&dir, &["rev-parse", "HEAD"]);
    (dir, Revision(at))
}

fn write(dir: &Path, p: &str, text: &str) {
    let path = dir.join(p);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn model(text: &str) -> Model {
    Model { files: [("mitra.toml".to_string(), vec![]), ("src/gate.mitra".to_string(), text.as_bytes().to_vec())].into(), entry: "src/gate.mitra".into() }
}

const ALL: Freedom = Freedom { model: false, code: true, tests: true, git: false };
const NONE: Freedom = Freedom { model: false, code: false, tests: false, git: false };

fn agent(tools: Vec<Tool>, may: Freedom) -> Agent {
    Agent { coder: Coder { kind: CoderKind::Fake }, prompt: Prompt("You are a careful engineer.".into()), tools, may }
}

fn settings(first: Vec<Turn>, next: Vec<Turn>, budget: Budget, implement: Freedom) -> Factory {
    Factory {
        folder: Folder(scratch("work")),
        registry: Registry {
            implement: agent(vec![Tool::Edit, Tool::Shell], implement),
            review: agent(vec![Tool::Mitra], NONE),
            fix: agent(vec![Tool::Edit, Tool::Shell], ALL),
            refactor: agent(vec![Tool::Edit], ALL),
            test: agent(vec![Tool::Edit], ALL),
        },
        schedule: Schedule { first, next },
        tests: TestKit { language: Language::Rust, capabilities: vec![Capability::RustUnit] },
        goal: Goal { accept_assumed: true },
        budget,
    }
}

fn budget(steps: i64, stall: i64) -> Budget {
    Budget { steps, turns: 20, tokens: 100_000, seconds: 600, stall }
}

fn world(repo: &Path, fake: &Fake) -> World {
    let mut hs = Harnesses::default();
    hs.0.insert(CoderKind::Fake, Rc::new(fake.clone()));
    World { repository: repo.to_string_lossy().into_owned(), mitra: Mitra { program: mitra() }, harnesses: hs, programs: vec![] }
}

fn request(m: Model, at: &Revision, mode: Mode, out: &str) -> Request {
    Request { model: m, at: at.clone(), build: Root(String::new()), model_root: Root(String::new()), output: Location(out.into()), mode }
}

fn writes(files: Vec<(&'static str, String)>, tokens: i64) -> impl FnMut(&Path, Turn, &Brief, &[Tool]) -> Result<Worked, Log> {
    move |dir, _, _, _| {
        for (p, text) in &files {
            write(dir, p, text);
        }
        Ok(Worked { reviews: Reviews::default(), tokens, reasoning: Log::of(format!("wrote {} files", files.len())) })
    }
}

fn reviews(text: &'static str) -> impl FnMut(&Path, Turn, &Brief, &[Tool]) -> Result<Worked, Log> {
    move |_, _, _, _| Ok(Worked { reviews: Reviews(text.into()), tokens: 5, reasoning: Log::of("reviewed") })
}

fn nothing_done() -> impl FnMut(&Path, Turn, &Brief, &[Tool]) -> Result<Worked, Log> {
    |_, _, _, _| Ok(Worked::default())
}

fn good_code() -> Vec<(&'static str, String)> {
    vec![("Cargo.toml", CARGO.to_string()), ("src/lib.rs", lib("a && b"))]
}

fn commits(repo: &Path, from: &Revision, to: &str) -> usize {
    git(repo, &["rev-list", "--count", &format!("{}..{to}", from.0)]).parse().unwrap()
}

// ---- The scenarios.

// mitra: supports Factory::model_first
// mitra: supports Mitra::checks
#[test]
fn a_model_mitra_refuses_writes_no_code() {
    let (repo, at) = origin(&[("README", "x")]);
    let fake = Fake::new();
    let f = settings(vec![Turn::Implement], vec![Turn::Fix], budget(3, 1), ALL);
    let r = f.run(&world(&repo, &fake), &request(model("subject Gate { fn both( }"), &at, Mode::Scratch, "out")).unwrap_err();
    assert_eq!(r.stop, Stop::Failed(Failure::ModelRefused));
    assert!(r.log.0.join("\n").contains("P003"), "Mitra's reasons are in the report: {:?}", r.log);
    assert!(fake.briefs().is_empty() && !f.folder.0.exists());
}

// mitra: supports Factory::branch_out
// mitra: supports Factory::judged_on_evidence
// mitra: supports Factory::tools_as_set
// mitra: supports Git::writes
// mitra: supports Coder::works
// mitra: supports TestKit::offers
#[test]
fn a_model_alone_is_built_in_one_step() {
    let (repo, at) = origin(&[("README", "the gate")]);
    let fake = Fake::new();
    fake.then(writes(good_code(), 100)).then(reviews("looks right")).then(nothing_done());
    let f = settings(vec![Turn::Implement, Turn::Review, Turn::Fix], vec![Turn::Fix], budget(3, 1), ALL);
    let d = f.run(&world(&repo, &fake), &request(model(MODEL), &at, Mode::Scratch, "factory/gate")).unwrap();
    let r = &d.report;
    assert_eq!(r.stop, Stop::Done, "{:?}", r.log);
    assert_eq!((r.steps, r.turns), (1, 3));
    assert_eq!(r.tests.failed, 0);
    assert!(r.tally.contradicted == 0 && r.tally.unsupported == 0 && r.tally.assumed + r.tally.explained >= 1, "{:?}", r.tally);
    assert_eq!(r.spent.tokens, 105);
    assert_eq!(r.reviews, Reviews("".into()), "the Fix turn after the review left no reviews");
    // The branch: from the revision, the request's commit and one per turn,
    // pushed to the repository.
    assert_eq!(d.branch.from, at);
    assert_eq!(git(&repo, &["rev-parse", "factory/gate"]), d.branch.tip.0);
    assert_eq!(commits(&repo, &at, "factory/gate"), 4, "{}", git(&repo, &["log", "--format=%s", "factory/gate"]));
    assert!(git(&repo, &["log", "--format=%s", "factory/gate"]).contains("factory: turn 2 (Review)"));
    // The three models: none at the revision; requested and output alike.
    assert!(r.old_model.files.is_empty());
    assert_eq!(r.output_model, r.requested_model);
    // Each agent got its own tools.
    let tools: Vec<Vec<Tool>> = fake.briefs().into_iter().map(|(_, _, t)| t).collect();
    assert_eq!(tools, vec![vec![Tool::Edit, Tool::Shell], vec![Tool::Mitra], vec![Tool::Edit, Tool::Shell]]);
}

// mitra: supports Factory::keeps_trying
// mitra: supports Mitra::explains
#[test]
fn a_failing_test_goes_back_to_the_next_turn() {
    let (repo, at) = origin(&[("README", "x")]);
    let fake = Fake::new();
    fake.then(writes(vec![("Cargo.toml", CARGO.to_string()), ("src/lib.rs", lib("a || b"))], 0))
        .then(reviews("`both` opens on one key"))
        .then(writes(good_code(), 0));
    let f = settings(vec![Turn::Implement, Turn::Review, Turn::Fix], vec![Turn::Fix], budget(3, 1), ALL);
    let d = f.run(&world(&repo, &fake), &request(model(MODEL), &at, Mode::Scratch, "out")).unwrap();
    assert_eq!(d.report.stop, Stop::Done, "{:?}", d.report.log);
    let briefs = fake.briefs();
    let fix = &briefs[2].1 .0;
    assert!(fix.contains("1 failed") && fix.contains("FAILED"), "the fix is told the test fails: {fix}");
    assert!(fix.contains("`both` opens on one key"), "and what the review found: {fix}");
    assert!(fix.contains("contradicted"), "and what Mitra contradicts");
}

// mitra: supports Factory::keeps_trying
#[test]
fn a_new_step_runs_while_the_goal_is_not_met() {
    let (repo, at) = origin(&[("README", "x")]);
    let fake = Fake::new();
    fake.then(writes(vec![("Cargo.toml", CARGO.to_string()), ("src/lib.rs", lib("a || b"))], 0)).then(writes(good_code(), 0));
    let f = settings(vec![Turn::Implement], vec![Turn::Fix], budget(3, 1), ALL);
    let d = f.run(&world(&repo, &fake), &request(model(MODEL), &at, Mode::Scratch, "out")).unwrap();
    assert_eq!(d.report.stop, Stop::Done, "{:?}", d.report.log);
    assert_eq!((d.report.steps, d.report.turns), (2, 2));
}

// mitra: supports Factory::bounded
#[test]
fn steps_that_change_nothing_stop_the_run() {
    let (repo, at) = origin(&[("README", "x")]);
    let fake = Fake::new();
    let f = settings(vec![Turn::Implement, Turn::Review], vec![Turn::Fix], budget(5, 1), ALL);
    let d = f.run(&world(&repo, &fake), &request(model(MODEL), &at, Mode::Scratch, "out")).unwrap();
    assert_eq!(d.report.stop, Stop::NoProgress);
    assert_eq!((d.report.steps, d.report.turns), (1, 2));
}

// mitra: supports Factory::bounded
#[test]
fn no_step_allowed_stops_at_once() {
    let (repo, at) = origin(&[("README", "x")]);
    let fake = Fake::new();
    let f = settings(vec![Turn::Implement], vec![Turn::Fix], budget(0, 1), ALL);
    let d = f.run(&world(&repo, &fake), &request(model(MODEL), &at, Mode::Scratch, "out")).unwrap();
    assert_eq!(d.report.stop, Stop::OutOfBudget);
    assert!(fake.briefs().is_empty());
}

// mitra: supports Factory::stops_on_failure
#[test]
fn a_harness_that_fails_stops_the_run_and_says_so() {
    let (repo, at) = origin(&[("README", "x")]);
    let fake = Fake::new();
    fake.then(|_, _, _, _| Err(Log::of("the model server is down")));
    let f = settings(vec![Turn::Implement, Turn::Review], vec![Turn::Fix], budget(3, 1), ALL);
    let d = f.run(&world(&repo, &fake), &request(model(MODEL), &at, Mode::Scratch, "out")).unwrap();
    assert_eq!(d.report.stop, Stop::Failed(Failure::Coder));
    assert_eq!((d.report.steps, d.report.turns), (1, 0));
    assert!(d.report.log.0.iter().any(|l| l.contains("the model server is down")));
    assert_eq!(commits(&repo, &at, "out"), 1, "only the request's commit");
}

// mitra: supports Factory::each_as_set
#[test]
fn a_turn_that_changes_the_model_when_it_may_not_is_thrown_away() {
    let (repo, at) = origin(&[("README", "x")]);
    let fake = Fake::new();
    let mut code = good_code();
    code.push(("src/gate.mitra", MODEL.replace("both keys turn", "a key turns")));
    fake.then(writes(code, 0)).then(writes(good_code(), 0));
    let f = settings(vec![Turn::Implement, Turn::Fix], vec![Turn::Fix], budget(3, 1), Freedom { model: false, ..ALL });
    let d = f.run(&world(&repo, &fake), &request(model(MODEL), &at, Mode::Scratch, "out")).unwrap();
    assert_eq!(d.report.stop, Stop::Done, "{:?}", d.report.log);
    assert_eq!(d.report.output_model, d.report.requested_model, "the model is the request's");
    assert!(fake.briefs()[1].1 .0.contains("thrown away"), "the next turn is told");
    assert_eq!(commits(&repo, &at, "out"), 2, "the request's commit and the Fix turn's");
}

// mitra: supports Factory::each_as_set
#[test]
fn a_model_change_allowed_is_in_the_report() {
    let (repo, at) = origin(&[("README", "x")]);
    let fake = Fake::new();
    let mut code = good_code();
    code.push(("src/gate.mitra", MODEL.replace("subject Gate {", "// Two keys, two people.\nsubject Gate {")));
    fake.then(writes(code, 0));
    let f = settings(vec![Turn::Implement], vec![Turn::Fix], budget(3, 1), Freedom { model: true, ..ALL });
    let d = f.run(&world(&repo, &fake), &request(model(MODEL), &at, Mode::Scratch, "out")).unwrap();
    assert_eq!(d.report.stop, Stop::Done, "{:?}", d.report.log);
    assert_ne!(d.report.output_model, d.report.requested_model);
    assert!(d.report.model_change.0.contains("+// Two keys, two people."), "{}", d.report.model_change.0);
}

// mitra: supports Remarks::pointed_out
#[test]
fn a_diff_whose_code_already_holds_needs_no_step() {
    let mut files = vec![("mitra.toml", String::new()), ("src/gate.mitra", MODEL.to_string())];
    files.extend(good_code());
    let refs: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let (repo, at) = origin(&refs);
    let fake = Fake::new();
    let new = model(&MODEL.replace("both keys turn", "both keys are turned"));
    let f = settings(vec![Turn::Implement], vec![Turn::Fix], budget(3, 1), ALL);
    let d = f.run(&world(&repo, &fake), &request(new, &at, Mode::Diff, "out")).unwrap();
    let r = &d.report;
    assert_eq!(r.stop, Stop::Done, "{:?}", r.log);
    assert_eq!(r.steps, 0);
    assert_eq!(r.remarks, vec![Remark::OldModelHolds, Remark::NewModelHeldBefore, Remark::TestsNotGrown]);
    assert_eq!(r.old_model.files["src/gate.mitra"], MODEL.as_bytes());
    assert!(fake.briefs().is_empty());
}

// mitra: supports Git::reads
#[test]
fn a_work_folder_at_the_revision_is_used_as_it_is() {
    let (repo, at) = origin(&[("README", "x")]);
    let f = Folder(scratch("work"));
    Git::prepare(&repo.to_string_lossy(), &f, &at).unwrap();
    write(&f.0, "target/kept", "build output, ignored by nothing: git would track it");
    std::fs::remove_file(f.0.join("target/kept")).unwrap();
    Git::prepare(&repo.to_string_lossy(), &f, &at).unwrap();
    assert_eq!(Git::head(&f).unwrap(), at);
    // Not at the revision, or changed: made so again.
    write(&f.0, "README", "changed");
    Git::prepare(&repo.to_string_lossy(), &f, &at).unwrap();
    assert_eq!(std::fs::read_to_string(f.0.join("README")).unwrap(), "x");
}

// mitra: supports Machine::set_up
#[test]
fn a_missing_program_stops_the_run_before_any_turn() {
    let (repo, at) = origin(&[("README", "x")]);
    let fake = Fake::new();
    let mut w = world(&repo, &fake);
    w.programs = vec!["no-such-harness".into()];
    let f = settings(vec![Turn::Implement], vec![Turn::Fix], budget(3, 1), ALL);
    let r = f.run(&w, &request(model(MODEL), &at, Mode::Scratch, "out")).unwrap_err();
    assert_eq!(r.stop, Stop::Failed(Failure::Setup));
    assert!(r.log.0.join("").contains("no-such-harness"));
    assert!(fake.briefs().is_empty());
}

#[test]
fn the_example_settings_read() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("factory.example.toml");
    let file = factory::settings::File::read(&path).unwrap();
    let (f, w) = file.factory(path.parent().unwrap()).unwrap();
    assert_eq!(f.schedule.first, vec![Turn::Implement, Turn::Review, Turn::Fix, Turn::Review, Turn::Fix]);
    assert_eq!(f.registry.review.may, NONE);
    assert_eq!(w.programs, vec!["opencode".to_string()]);
}
