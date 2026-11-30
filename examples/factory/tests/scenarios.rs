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
    // A build from scratch clears the sources only: the README stays.
    assert_eq!(git(&repo, &["show", "factory/gate:README"]), "the gate");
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

// mitra: supports Factory::only_good_code
// An agent that may change the model weakens it to fit wrong code: the
// goal is judged on the requested model, so the run does not succeed.
#[test]
fn a_weakened_model_does_not_meet_the_goal() {
    let (repo, at) = origin(&[("README", "x")]);
    let fake = Fake::new();
    let wrong = "// mitra: implements Gate::both\npub fn both(a: bool, b: bool) -> bool { a || b }\n\n#[cfg(test)]\nmod tests {\n    // mitra: supports Gate::ands\n    #[test]\n    fn ands() {\n        for (a, b) in [(true, true), (true, false), (false, true), (false, false)] {\n            println!(\"mitra: row both ({a}, {b}) -> {}\", super::both(a, b));\n        }\n    }\n}\n";
    let weak = MODEL.replace("c == (a && b)", "c == (a || b)").replace("only when both keys turn", "when a key turns");
    fake.then(writes(vec![("Cargo.toml", CARGO.to_string()), ("src/lib.rs", wrong.to_string()), ("src/gate.mitra", weak)], 0));
    let f = settings(vec![Turn::Implement], vec![Turn::Fix], budget(1, 1), Freedom { model: true, ..ALL });
    let d = f.run(&world(&repo, &fake), &request(model(MODEL), &at, Mode::Scratch, "out")).unwrap();
    let r = &d.report;
    assert_eq!(r.stop, Stop::OutOfBudget, "{:?}", r.log);
    assert!(r.tally.contradicted + r.tally.unsupported > 0, "the requested model is not met: {:?}", r.tally);
    assert_ne!(r.output_model, r.requested_model, "the change is proposed in the report");
}

// mitra: supports Judge::no_tests_dropped
#[test]
fn a_turn_that_drops_passing_tests_is_thrown_away() {
    let (repo, at) = origin(&[("README", "x")]);
    let fake = Fake::new();
    let mut code = good_code();
    code.push(("tests/extra.rs", "#[test]\nfn extra() {}\n".to_string()));
    fake.then(writes(code, 0)).then(|dir: &Path, _: Turn, _: &Brief, _: &[Tool]| {
        std::fs::remove_file(dir.join("tests/extra.rs")).unwrap();
        Ok(Worked { reasoning: Log::of("that test was useless"), ..Worked::default() })
    });
    let f = settings(vec![Turn::Implement, Turn::Fix, Turn::Fix], vec![Turn::Fix], budget(1, 1), ALL);
    let d = f.run(&world(&repo, &fake), &request(model(MODEL), &at, Mode::Scratch, "out")).unwrap();
    assert_eq!(d.report.stop, Stop::Done, "{:?}", d.report.log);
    assert_eq!(d.report.tests.run, 2, "the test is still there");
    assert!(fake.briefs()[2].1 .0.contains("may not be deleted"), "the next turn is told");
    // The request, the Implement turn, the last Fix (it changed nothing).
    assert_eq!(commits(&repo, &at, "out"), 3);
    assert_eq!(git(&repo, &["show", "out:tests/extra.rs"]), "#[test]\nfn extra() {}");
}

// mitra: supports Git::guarded
#[test]
fn a_change_outside_the_build_and_the_model_is_thrown_away() {
    let (repo, at) = origin(&[("README", "x")]);
    let fake = Fake::new();
    let app = || vec![("app/Cargo.toml", CARGO.to_string()), ("app/src/lib.rs", lib("a && b"))];
    let mut code = app();
    code.push(("README", "rewritten by an agent".to_string()));
    fake.then(writes(code, 0)).then(writes(app(), 0));
    let f = settings(vec![Turn::Implement, Turn::Fix], vec![Turn::Fix], budget(1, 1), ALL);
    let q = Request { build: Root("app".into()), ..request(model(MODEL), &at, Mode::Scratch, "out") };
    let d = f.run(&world(&repo, &fake), &q).unwrap();
    assert_eq!(d.report.stop, Stop::Done, "{:?}", d.report.log);
    assert!(fake.briefs()[1].1 .0.contains("outside the build"), "the next turn is told");
    assert_eq!(git(&repo, &["show", "out:README"]), "x");
    assert_eq!(commits(&repo, &at, "out"), 2, "the request's commit and the Fix turn's");
}

// mitra: supports Git::guarded
#[test]
fn a_branch_the_factory_did_not_make_is_not_moved() {
    let (repo, at) = origin(&[("README", "x")]);
    let fake = Fake::new();
    fake.then(writes(good_code(), 0));
    let f = settings(vec![Turn::Implement], vec![Turn::Fix], budget(1, 1), ALL);
    let r = f.run(&world(&repo, &fake), &request(model(MODEL), &at, Mode::Scratch, "main")).unwrap_err();
    assert_eq!(r.stop, Stop::Failed(Failure::Git));
    assert!(r.log.0.join("").contains("does not move a branch it did not make"), "{:?}", r.log);
    assert!(fake.briefs().is_empty(), "refused before any turn");
    assert_eq!(git(&repo, &["rev-parse", "main"]), at.0);
    // Under factory/, a branch is the factory's: run twice, moved twice.
    for _ in 0..2 {
        let fake = Fake::new();
        fake.then(writes(good_code(), 0));
        let d = f.run(&world(&repo, &fake), &request(model(MODEL), &at, Mode::Scratch, "factory/again")).unwrap();
        assert_eq!(git(&repo, &["rev-parse", "factory/again"]), d.branch.tip.0);
    }
}

// mitra: supports Factory::bounded
#[test]
fn tokens_spent_stop_the_step_before_its_next_turn() {
    let (repo, at) = origin(&[("README", "x")]);
    let fake = Fake::new();
    fake.then(writes(good_code(), 100)).then(reviews("never asked"));
    let f = settings(vec![Turn::Implement, Turn::Review, Turn::Fix], vec![Turn::Fix], Budget { tokens: 50, ..budget(3, 1) }, ALL);
    let d = f.run(&world(&repo, &fake), &request(model(MODEL), &at, Mode::Scratch, "out")).unwrap();
    assert_eq!((d.report.steps, d.report.turns, d.report.spent.tokens), (1, 1, 100));
    assert_eq!(fake.briefs().len(), 1);
}

// mitra: supports Git::reads
#[test]
fn a_work_folder_of_another_repository_is_not_reused() {
    let (repo, at) = origin(&[("README", "x")]);
    let (other, _) = origin(&[("README", "y")]);
    let f = Folder(scratch("work"));
    Git::prepare(&repo.to_string_lossy(), &f, &at).unwrap();
    let err = Git::prepare(&other.to_string_lossy(), &f, &at).unwrap_err();
    assert!(err.0.join("").contains("is a clone of"), "{err:?}");
}

// With the real Claude Code, on the user's own login: the gate from
// scratch. Ignored by default (it spends inference); run it with
// `cargo test --release -- --ignored claude_code`.
#[test]
#[ignore]
fn claude_code_builds_the_gate() {
    use factory::tools::coder::ClaudeCode;
    let (repo, at) = origin(&[("README", "the gate")]);
    let mut w = world(&repo, &Fake::new());
    w.harnesses.0.insert(CoderKind::ClaudeCode, Rc::new(ClaudeCode { program: "claude".into(), model: None }));
    w.programs = vec!["claude".into()];
    let claude = |tools: Vec<Tool>, may: Freedom, prompt: &str| Agent { coder: Coder { kind: CoderKind::ClaudeCode }, prompt: Prompt(prompt.into()), tools, may };
    let build = "Write the Rust crate (Cargo.toml with an empty [workspace] table, src/lib.rs) the Mitra model asks for. Tie each function to the model with a comment `// mitra: implements Part::f` above it. In a unit test tied with `// mitra: supports Part::ensure_name`, print each case it checks as `mitra: row f (args) -> value` and assert the results.";
    let f = Factory {
        registry: Registry {
            implement: claude(vec![Tool::Edit, Tool::Shell, Tool::Mitra], ALL, build),
            review: claude(vec![Tool::Mitra], NONE, "Review the code against the Mitra model. Say what is wrong, briefly. Change nothing."),
            fix: claude(vec![Tool::Edit, Tool::Shell, Tool::Mitra], ALL, "Fix what the brief says is wrong."),
            refactor: claude(vec![Tool::Edit], ALL, "Simplify."),
            test: claude(vec![Tool::Edit], ALL, "Add tests."),
        },
        ..settings(vec![Turn::Implement, Turn::Review], vec![Turn::Fix], Budget { steps: 2, turns: 4, tokens: 400_000, seconds: 900, stall: 1 }, ALL)
    };
    let d = f.run(&w, &request(model(MODEL), &at, Mode::Scratch, "factory/claude")).unwrap();
    let r = &d.report;
    println!("stop {:?}, {} steps, {} turns, {:?}, {:?}\nreasoning:\n{}\nreviews:\n{}\nlog:\n{}", r.stop, r.steps, r.turns, r.spent, r.tally, r.reasoning.0.join("\n"), r.reviews.0, r.log.0.join("\n"));
    assert!(r.spent.tokens > 0, "tokens are counted");
    assert_eq!(r.stop, Stop::Done);
}

#[test]
fn the_example_settings_read() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("factory.example.toml");
    let file = factory::settings::File::read(&path).unwrap();
    let (f, w) = file.factory(path.parent().unwrap()).unwrap();
    assert_eq!(f.schedule.first, vec![Turn::Implement, Turn::Review, Turn::Fix, Turn::Review, Turn::Fix]);
    assert_eq!(f.registry.review.may, NONE);
    assert_eq!(w.programs, vec!["claude".to_string()]);
}
