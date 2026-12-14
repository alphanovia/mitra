//! The implementation of src/e2e.mitra's `evals runs`: each test runs
//! the real `Factory::run` on a scripted world and prints, in Mitra's
//! value syntax, every given the model's row names, then the row of the
//! evaluation function. `mitra explain` matches these measured runs to
//! the rows (X021 otherwise).
//!
//! Workaround W5 (review/e2e-subject-baseline.md): nothing here is generated from the
//! model. The world's answers are written again in Rust, every value is
//! printed by hand, and the factory's own helpers that the model leaves
//! opaque (`stopped`, `noted`, `line`, `message`, the empty values, the
//! briefs) are not calls the fakes can see: their givens are printed
//! after the run, by replaying what the factory did.

use mitra_factory::briefing::Briefing;
use mitra_factory::factory::{faulted, line, message, no_code, noted, stopped, Agent, Agents, Factory};
use mitra_factory::vocabulary::*;
use mitra_factory::world::{Build, Coder, Git, Machine, Mitra};
use std::cell::RefCell;
use std::fmt::Debug;
use std::rc::Rc;

// ---- Mitra values, by hand.

/// Opaque values print as `#name`: a name per value, by type and value.
#[derive(Default)]
struct Names(RefCell<Vec<(String, String)>>);

impl Names {
    fn key<T: Debug>(v: &T) -> String {
        format!("{}:{v:?}", std::any::type_name::<T>())
    }
    fn name<T: Debug>(&self, v: &T, n: &str) {
        self.0.borrow_mut().push((Self::key(v), n.to_string()));
    }
    fn of<T: Debug>(&self, v: &T) -> String {
        let k = Self::key(v);
        let mut all = self.0.borrow_mut();
        if let Some((_, n)) = all.iter().find(|(x, _)| *x == k) {
            return format!("#{n}");
        }
        let n = format!("v{}", all.len());
        all.push((k, n.clone()));
        format!("#{n}")
    }
}

fn failure(f: &Failure) -> String {
    format!("{f:?}")
}
fn stop(s: &Stop) -> String {
    match s {
        Stop::Failed(f) => format!("Failed({})", failure(f)),
        s => format!("{s:?}"),
    }
}
fn spent(s: &Spent) -> String {
    format!("Spent {{ tokens: {}, seconds: {} }}", s.tokens, s.seconds)
}
fn tests(n: &Names, t: &Tests) -> String {
    {
        let _ = n;
        format!("Tests {{ run: {}, failed: {}, lint: {}, said: Log {{ .. }}, .. }}", t.run, t.failed, t.lint)
    }
}
fn tally(n: &Names, y: &Tally) -> String {
    format!(
        "Tally {{ explained: {}, assumed: {}, contradicted: {}, unsupported: {}, unmeasured: {}, said: {} }}",
        y.explained,
        y.assumed,
        y.contradicted,
        y.unsupported,
        y.unmeasured,
        n.of(&y.said)
    )
}
fn report(n: &Names, r: &Report) -> String {
    let lost: Vec<String> = r.lost.iter().map(|p| n.of(p)).collect();
    format!(
        "Report {{ stop: {}, cycles: {}, spent: {}, tests: {}, tally: {}, input: {}, output: {}, change: {}, lost: [{}], log: {} }}",
        stop(&r.stop),
        r.cycles,
        spent(&r.spent),
        tests(n, &r.tests),
        tally(n, &r.tally),
        n.of(&r.input),
        n.of(&r.output),
        n.of(&r.change),
        lost.join(", "),
        n.of(&r.log)
    )
}
fn session(n: &Names, x: &Session) -> String {
    format!(
        "Session {{ model: {}, tree: {}, done: {}, focus: {}, summary: {}, spent: {} }}",
        n.of(&x.model),
        n.of(&x.tree),
        x.done,
        n.of(&x.focus),
        n.of(&x.summary),
        spent(&x.spent)
    )
}
fn fault(n: &Names, e: &Fault) -> String {
    format!("Fault {{ said: {}, spent: {} }}", n.of(&e.said), spent(&e.spent))
}
fn run_state(n: &Names, w: &Run) -> String {
    format!(
        "Run {{ model: {}, tree: {}, tip: {}, tests: {}, tally: {}, size: {}, cycles: {}, stall: {}, spent: {}, focus: {}, last: {}, stop: {}, log: {} }}",
        n.of(&w.model),
        n.of(&w.tree),
        n.of(&w.tip),
        tests(n, &w.tests),
        tally(n, &w.tally),
        w.size,
        w.cycles,
        w.stall,
        spent(&w.spent),
        n.of(&w.focus),
        n.of(&w.last),
        w.stop.as_ref().map_or("None".to_string(), |s| format!("Some({})", stop(s))),
        n.of(&w.log)
    )
}
fn result<T, E>(r: &Result<T, E>, ok: impl Fn(&T) -> String, err: impl Fn(&E) -> String) -> String {
    match r {
        Ok(v) => format!("Ok({})", ok(v)),
        Err(e) => format!("Err({})", err(e)),
    }
}

const FACTORY: &str = "Factory { folder: Folder { .. }, agents: Agents { intuition: Agent { coder: Coder { .. }, prompt: Prompt { .. } }, search: Agent { coder: Coder { .. }, prompt: Prompt { .. } }, compress: Agent { coder: Coder { .. }, prompt: Prompt { .. } } }, budget: Budget { cycles: 3, tokens: 1000, seconds: 600, stall: 2 }, .. }";

fn given(f: &str, args: &[String], gave: String) {
    println!("mitra: given {f} ({}) -> {gave}", args.join(", "));
}

// ---- The scripted world: each answer as the row's given says, printed.

#[derive(Default)]
struct World {
    names: Names,
    probe: Option<Result<(), Log>>,
    check: Option<Result<(), Log>>,
    start: Option<Result<Revision, Log>>,
    none: Tests,
    none_tally: Tally,
    none_size: i64,
    work: Option<Result<Session, Fault>>,
    tree: Tests,
    tree_tally: Tally,
    tree_size: i64,
    commit: Option<Revision>,
    diff: Diff,
    branch: Option<Result<Branch, Log>>,
    briefs: RefCell<Vec<Brief>>,
}

type Shared = Rc<World>;

struct W(Shared);

impl Git for W {
    fn start(&self, _: &Folder, q: &Request) -> Result<Revision, Log> {
        let r = self.0.start.clone().expect("no start scripted");
        let n = &self.0.names;
        given("Git::start", &["Folder { .. }".into(), request_text(n, q)], result(&r, |t| n.of(t), |l| n.of(l)));
        r
    }
    fn commit(&self, _: &Folder, tip: &Revision, m: &Log) -> Result<Revision, Log> {
        let r = self.0.commit.clone().expect("no commit scripted");
        let n = &self.0.names;
        given("Git::commit", &["Folder { .. }".into(), n.of(tip), n.of(m)], format!("Ok({})", n.of(&r)));
        Ok(r)
    }
    fn change(&self, _: &Folder, _: &Revision, _: &Revision) -> Diff {
        Diff("change".into())
    }
    fn diff(&self, old: &Model, new: &Model) -> Diff {
        let n = &self.0.names;
        given("Git::diff", &[n.of(old), n.of(new)], n.of(&self.0.diff));
        self.0.diff.clone()
    }
    fn branch(&self, _: &Folder, from: &Revision, tip: &Revision, to: &Location) -> Result<Branch, Log> {
        let r = self.0.branch.clone().expect("no branch scripted");
        let n = &self.0.names;
        given("Git::branch", &["Folder { .. }".into(), n.of(from), n.of(tip), n.of(to)], result(&r, |b| n.of(b), |l| n.of(l)));
        r
    }
}

impl Mitra for W {
    fn check(&self, m: &Model) -> Result<Model, Log> {
        let r = self.0.check.clone().expect("no check scripted").map(|_| m.clone());
        let n = &self.0.names;
        given("Mitra::check", &[n.of(m)], result(&r, |m| n.of(m), |l| n.of(l)));
        r
    }
    fn explain(&self, _: &Folder, m: &Model, t: &Tree, r: &Tests) -> Tally {
        let n = &self.0.names;
        let y = if *t == no_code() { self.0.none_tally.clone() } else { self.0.tree_tally.clone() };
        given("Mitra::explain", &[n.of(m), n.of(t), tests(n, r)], tally(n, &y));
        y
    }
    fn lost(&self, old: &Model, new: &Model) -> Vec<Promise> {
        let n = &self.0.names;
        given("Mitra::lost", &[n.of(old), n.of(new)], "[]".into());
        vec![]
    }
}

impl Build for W {
    fn run(&self, _: &Folder, t: &Tree) -> Tests {
        let n = &self.0.names;
        let r = if *t == no_code() { self.0.none.clone() } else { self.0.tree.clone() };
        given("Build::run", &[n.of(t)], tests(n, &r));
        r
    }
    fn size(&self, m: &Model, t: &Tree) -> i64 {
        let n = &self.0.names;
        let s = if *t == no_code() { self.0.none_size } else { self.0.tree_size };
        given("Build::size", &[n.of(m), n.of(t)], s.to_string());
        s
    }
}

impl Machine for W {
    fn probe(&self, f: &Folder, _: &[&dyn Coder]) -> Result<Folder, Log> {
        let r = self.0.probe.clone().expect("no probe scripted").map(|_| f.clone());
        let n = &self.0.names;
        given("Machine::probe", &["Folder { .. }".into(), "[Coder { .. }, Coder { .. }, Coder { .. }]".into()], result(&r, |_| n.of(&"folder"), |l| n.of(l)));
        r
    }
}

impl Coder for W {
    fn work(&self, b: &Brief, _: &Folder, _: &str) -> Result<Session, Fault> {
        self.0.briefs.borrow_mut().push(b.clone());
        let r = self.0.work.clone().expect("no session scripted");
        let n = &self.0.names;
        given("Coder::work", &["Coder { .. }".into(), n.of(b), "Folder { .. }".into()], result(&r, |x| session(n, x), |e| fault(n, e)));
        r
    }
    fn name(&self) -> String {
        "scripted".into()
    }
}

fn factory(w: &Shared) -> Factory {
    let coder: Rc<dyn Coder> = Rc::new(W(w.clone()));
    let agent = |p: &str| Agent { coder: coder.clone(), prompt: Prompt(p.into()) };
    Factory {
        folder: Folder { path: "/work".into(), repository: "/repo".into(), model_root: String::new(), build_root: String::new() },
        agents: Agents { intuition: agent("intuition"), search: agent("search"), compress: agent("compress") },
        budget: Budget { cycles: 3, tokens: 1000, seconds: 600, stall: 2 },
        git: Box::new(W(w.clone())),
        mitra: Box::new(W(w.clone())),
        build: Box::new(W(w.clone())),
        machine: Box::new(W(w.clone())),
    }
}

fn request() -> Request {
    let model = Model { files: [("m.mitra".to_string(), b"subject A { ensure e: \"x\"; }\n".to_vec())].into(), entry: "m.mitra".into() };
    Request { model, ask: Prompt("the ask".into()), at: Revision("at".into()), output: Location("out".into()) }
}

/// The world's names, as the rows write them.
fn world() -> World {
    let w = World::default();
    let q = request();
    w.names.name(&q.model, "model");
    w.names.name(&q.ask, "ask");
    w.names.name(&q.at, "at");
    w.names.name(&q.output, "out");
    w.names.name(&Log::of("why"), "why");
    w.names.name(&"folder", "folder");
    w
}

fn request_text(n: &Names, q: &Request) -> String {
    format!("Request {{ model: {}, ask: {}, at: {}, output: {} }}", n.of(&q.model), n.of(&q.ask), n.of(&q.at), n.of(&q.output))
}

// ---- The tests of `evals runs`, as the model writes them: one truth
// per `then`, in order.

fn failed_before_cycles(r: &Result<Delivery, Report>, cause: Failure) -> (bool, bool) {
    match r {
        Err(x) => (x.stop == Stop::Failed(cause), x.cycles == 0),
        Ok(_) => (false, false),
    }
}

fn delivered(r: &Result<Delivery, Report>, s: Stop, cycles: i64) -> (bool, bool) {
    match r {
        Ok(d) => (d.report.stop == s, d.report.cycles == cycles),
        Err(_) => (false, false),
    }
}

// mitra: implements EndToEndEvaluation::model_refused
fn model_refused(f: &Factory, q: &Request) -> (bool, bool) {
    failed_before_cycles(&f.run(q), Failure::ModelRefused)
}

// mitra: implements EndToEndEvaluation::machine_not_ready
fn machine_not_ready(f: &Factory, q: &Request) -> (bool, bool) {
    failed_before_cycles(&f.run(q), Failure::Environment)
}

// mitra: implements EndToEndEvaluation::git_cannot_start
fn git_cannot_start(f: &Factory, q: &Request) -> (bool, bool) {
    failed_before_cycles(&f.run(q), Failure::Git)
}

// mitra: implements EndToEndEvaluation::harness_fails_twice
fn harness_fails_twice(f: &Factory, q: &Request) -> (bool, bool) {
    delivered(&f.run(q), Stop::Failed(Failure::Harness), 1)
}

// mitra: implements EndToEndEvaluation::done_in_one
fn done_in_one(f: &Factory, q: &Request) -> (bool, bool) {
    delivered(&f.run(q), Stop::Done, 1)
}

// mitra: implements EndToEndEvaluation::branch_refused
fn branch_refused(f: &Factory, q: &Request) -> (bool, bool) {
    match f.run(q) {
        Err(x) => (x.stop == Stop::Failed(Failure::Git), x.cycles == 1),
        Ok(_) => (false, false),
    }
}

/// The givens for `Factory::stopped`, which the fakes cannot see.
fn print_stopped(w: &World, q: &Request, cause: Failure) {
    let n = &w.names;
    let l = Log::of("why");
    given("Factory::stopped", &[request_text(n, q), failure(&cause), n.of(&l)], report(n, &stopped(q, cause, l.clone())));
}

/// The givens of the first state, which the fakes cannot see (W5): the
/// empty values and the first brief.
fn first_state(w: &World, q: &Request) -> (Run, Brief) {
    let w0 = Run {
        model: q.model.clone(),
        tree: no_code(),
        tip: w.start.clone().unwrap().unwrap(),
        tests: w.none.clone(),
        tally: w.none_tally.clone(),
        size: w.none_size,
        cycles: 0,
        stall: 0,
        spent: Spent::default(),
        focus: Focus::default(),
        last: Diff::default(),
        stop: None,
        log: Log::default(),
    };
    let f = factory(&Rc::new(World::default()));
    let b = Briefing::intuition(&f.agents.intuition.prompt, &q.ask, &f.folder, &w0);
    (w0, b)
}

fn print_start(w: &World, q: &Request) -> Run {
    let n = &w.names;
    given("Factory::no_code", &[], n.of(&no_code()));
    given("Factory::no_focus", &[], n.of(&Focus::default()));
    given("Factory::no_diff", &[], n.of(&Diff::default()));
    given("Factory::empty_log", &[], n.of(&Log::default()));
    let (w0, b) = first_state(w, q);
    given("Briefing::intuition", &["Prompt { .. }".into(), n.of(&q.ask), "Folder { .. }".into(), run_state(n, &w0)], n.of(&b));
    w0
}

/// The row of a test: what it took, and one truth per `then`.
fn row(test: &str, n: &Names, q: &Request, got: (bool, bool)) {
    println!("mitra: row EndToEndEvaluation::{test} ({FACTORY}, {}) -> ({}, {})", request_text(n, q), got.0, got.1);
}

/// The row of `Factory::run` itself, for the factory's own end-to-end
/// examples (the same scenarios, with an exact `then`): the run again.
/// Givens print before the row they belong to: the run, then the
/// helpers' givens, then the row.
fn run_row(w: &World, f: &Factory, q: &Request, helpers: impl Fn()) {
    let n = &w.names;
    let r = f.run(q);
    helpers();
    let got = result(&r, |d| format!("Delivery {{ branch: {}, report: {} }}", n.of(&d.branch), report(n, &d.report)), |e| report(n, e));
    println!("mitra: row Factory::run ({FACTORY}, {}) -> {got}", request_text(n, q));
}

// ---- The tests of `evals runs`, one Rust test each.

fn failing_early(set: impl Fn(&mut World), cause: Failure, test: &str, run: fn(&Factory, &Request) -> (bool, bool)) {
    let mut w = world();
    set(&mut w);
    let w = Rc::new(w);
    let (f, q) = (factory(&w), request());
    run_row(&w, &f, &q, || print_stopped(&w, &q, cause));
    let got = run(&f, &q);
    print_stopped(&w, &q, cause);
    row(test, &w.names, &q, got);
    assert_eq!(got, (true, true));
}

// mitra: supports Factory::robust
#[test]
fn a_refused_model_builds_nothing() {
    failing_early(
        |w| {
            w.probe = Some(Ok(()));
            w.check = Some(Err(Log::of("why")));
        },
        Failure::ModelRefused,
        "model_refused",
        model_refused,
    );
}

// mitra: supports Factory::equipped
#[test]
fn a_machine_not_ready_builds_nothing() {
    failing_early(|w| w.probe = Some(Err(Log::of("why"))), Failure::Environment, "machine_not_ready", machine_not_ready);
}

// mitra: supports Factory::robust
#[test]
fn git_that_cannot_start_builds_nothing() {
    failing_early(
        |w| {
            w.probe = Some(Ok(()));
            w.check = Some(Ok(()));
            w.start = Some(Err(Log::of("why")));
        },
        Failure::Git,
        "git_cannot_start",
        git_cannot_start,
    );
}

/// A world that starts a first cycle: the givens of START in e2e.mitra.
fn started() -> World {
    let mut w = world();
    w.probe = Some(Ok(()));
    w.check = Some(Ok(()));
    w.start = Some(Ok(Revision("tip".into())));
    w.none = Tests { run: 0, failed: 1, lint: 0, said: Log::of("nobuild"), output: String::new() };
    w.none_tally = Tally { unsupported: 1, said: Log::of("said"), ..Tally::default() };
    w.none_size = 4;
    w.diff = Diff("change".into());
    let n = &w.names;
    n.name(&Revision("tip".into()), "tip");
    n.name(&no_code(), "none");
    n.name(&w.none, "tests");
    n.name(&Log::of("said"), "said");
    n.name(&Focus::default(), "focus");
    n.name(&Diff::default(), "diff");
    n.name(&Log::default(), "log");
    n.name(&w.diff, "change");
    w
}

// mitra: supports Factory::robust
#[test]
fn a_harness_failing_twice_fails_the_run() {
    let mut w = started();
    let asleep = Log::of("asleep");
    let e = Fault { said: asleep.clone(), spent: Spent { tokens: 10, seconds: 5 } };
    w.work = Some(Err(e.clone()));
    w.branch = Some(Ok(Branch { name: "out".into(), from: Revision("at".into()), tip: Revision("tip".into()) }));
    w.names.name(&asleep, "asleep");
    let (_, b) = first_state(&w, &request());
    w.names.name(&b, "brief");
    w.names.name(&Branch { name: "out".into(), from: Revision("at".into()), tip: Revision("tip".into()) }, "branch");
    let w = Rc::new(w);
    let (f, q) = (factory(&w), request());
    let n = &w.names;
    let helpers = || {
        let w0 = print_start(&w, &q);
        // The second try is briefed on the run after the first fault.
        let w1 = faulted(w0.clone(), e.clone());
        let b1 = Briefing::intuition(&f.agents.intuition.prompt, &q.ask, &f.folder, &w1);
        given("Briefing::intuition", &["Prompt { .. }".into(), n.of(&q.ask), "Folder { .. }".into(), run_state(n, &w1)], n.of(&b1));
        given("Factory::noted", &[n.of(&w0.log), n.of(&asleep)], n.of(&w1.log));
        let l2 = noted(w1.log.clone(), asleep.clone());
        n.name(&l2, "log2");
        given("Factory::noted", &[n.of(&w1.log), n.of(&asleep)], n.of(&l2));
    };
    run_row(&w, &f, &q, helpers);
    let got = harness_fails_twice(&f, &q);
    helpers();
    row("harness_fails_twice", n, &q, got);
    assert_eq!(got, (true, true));
}

/// Intuition says done on a clean build: the givens of DONE_SESSION.
fn done_session(branch: Result<Branch, Log>) -> (Shared, Session) {
    let mut w = started();
    let x = Session {
        model: request().model,
        tree: Tree { files: [("src/lib.rs".to_string(), b"pub fn f() {}\n".to_vec())].into() },
        done: true,
        focus: Focus("next".into()),
        summary: Log::of("built"),
        spent: Spent { tokens: 10, seconds: 5 },
    };
    w.work = Some(Ok(x.clone()));
    w.tree = Tests { run: 2, failed: 0, lint: 0, said: Log::of("passed"), output: String::new() };
    w.tree_tally = Tally { explained: 5, assumed: 2, unsupported: 1, said: Log::of("asks"), ..Tally::default() };
    w.tree_size = 30;
    w.commit = Some(Revision("tip2".into()));
    if let Ok(b) = &branch {
        w.names.name(b, "branch");
    }
    w.branch = Some(branch);
    let (_, b) = first_state(&w, &request());
    w.names.name(&b, "brief");
    w.names.name(&message(Role::Intuition, &x), "message");
    let n = &w.names;
    n.name(&x.tree, "tree");
    n.name(&x.focus, "focus2");
    n.name(&x.summary, "summary");
    n.name(&Log::of("asks"), "asks");
    n.name(&Revision("tip2".into()), "tip2");
    (Rc::new(w), x)
}

fn print_done(w: &World, q: &Request, x: &Session) -> Log {
    let n = &w.names;
    let w0 = print_start(w, q);
    let m = message(Role::Intuition, x);
    given("Factory::message", &["Intuition".into(), session(n, x)], n.of(&m));
    // The model's `line` takes no cycle; the code's does (a divergence).
    let l = line(0, Role::Intuition, x, &w.tree, &w.tree_tally, w.tree_size);
    n.name(&l, "line");
    given("Factory::line", &["Intuition".into(), session(n, x), tests(n, &w.tree), tally(n, &w.tree_tally), w.tree_size.to_string()], n.of(&l));
    // An empty log noted with a line is that line: the same value, so
    // the same name (the model's rows say `-> #line`).
    let l2 = noted(w0.log.clone(), l.clone());
    given("Factory::noted", &[n.of(&w0.log), n.of(&l)], n.of(&l2));
    l2
}

// mitra: supports Factory::only_checked
#[test]
fn done_on_a_clean_build_in_one_cycle() {
    let (w, x) = done_session(Ok(Branch { name: "out".into(), from: Revision("at".into()), tip: Revision("tip2".into()) }));
    let (f, q) = (factory(&w), request());
    run_row(&w, &f, &q, || {
        print_done(&w, &q, &x);
    });
    let got = done_in_one(&f, &q);
    print_done(&w, &q, &x);
    row("done_in_one", &w.names, &q, got);
    assert_eq!(got, (true, true));
}

// mitra: supports Factory::robust
#[test]
fn a_branch_git_refuses_fails_the_run_after_its_cycle() {
    let (w, x) = done_session(Err(Log::of("why")));
    let (f, q) = (factory(&w), request());
    let got = branch_refused(&f, &q);
    let l2 = print_done(&w, &q, &x);
    let n = &w.names;
    let l3 = noted(l2.clone(), Log::of("why"));
    n.name(&l3, "log3");
    given("Factory::noted", &[n.of(&l2), n.of(&Log::of("why"))], n.of(&l3));
    row("branch_refused", n, &q, got);
    assert_eq!(got, (true, true));
}
