//! The factory's promises, played on the factory: the system side of the
//! `evals` blocks of `src/evals.mitra`. Each line of a block's table is
//! what happens, where one then looks, and what must be seen there. The
//! table is written once, in the model: a test here reads its lines, does
//! what each says to the real factory (tests/plant), prints what was seen
//! as a row `mitra explain` reads, and then asserts every line.

mod fakes;
mod plant;
mod toy;

use mitra_lang::simulation::Value;
use mitra_lang::{parse, print};
use plant::{done, plays};
use std::path::Path;
use std::sync::OnceLock;

/// The factory's model, read as `mitra check` reads it.
fn model() -> &'static mitra_lang::model::Model {
    static MODEL: OnceLock<mitra_lang::model::Model> = OnceLock::new();
    MODEL.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let main = root.join("src/factory.mitra");
        let project = mitra_store::project::project(root, &main, &[]);
        let source = std::fs::read_to_string(&main).unwrap();
        parse::load(&source, &project, &parse::Settings::default()).unwrap_or_else(|l| panic!("{}: {:?}", l.file, l.error))
    })
}

/// Plays the test `at` through what the model calls `run.0`: a line's last
/// value is what must be seen, the others what is done.
fn play(at: &str, run: (&str, fn(&[Value]) -> Value)) {
    let (part, name) = at.rsplit_once("::").unwrap();
    let mut parts = model().parts.iter().filter(|p| p.name == part);
    let test = parts.find_map(|p| p.functions.iter().find(|f| f.name == name)).unwrap_or_else(|| panic!("the model has no test `{at}`"));
    assert!(!test.facts.is_empty(), "`{at}` has no line");
    let mut wrong = vec![];
    for (i, line) in test.facts.iter().enumerate() {
        let (want, given) = line.takes.split_last().unwrap();
        let got = (run.1)(given);
        println!("mitra: row {} {} -> {}", run.0, print::values(given), print::value(&got));
        if &got != want {
            wrong.push(format!("line {} of `{at}`:\n  given {}\n  gave  {}\n  want  {}", i + 1, print::values(given), print::value(&got), print::value(want)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

const PLAYS: (&str, fn(&[Value]) -> Value) = ("plays", plays);
const DONE: (&str, fn(&[Value]) -> Value) = ("done", done);

// mitra: implements Judge::strict_runs
#[test]
fn judge_strict() {
    play("Judge::strict_runs", DONE);
}

// mitra: implements Judge::bounded_runs
#[test]
fn judge_bounded() {
    play("Judge::bounded_runs", PLAYS);
}

// mitra: implements Factory::focused_runs
#[test]
fn factory_focused() {
    play("Factory::focused_runs", PLAYS);
}

// mitra: implements Factory::only_checked_runs
#[test]
fn factory_only_checked() {
    play("Factory::only_checked_runs", PLAYS);
}

// mitra: implements Factory::faithful_runs
#[test]
fn factory_faithful() {
    play("Factory::faithful_runs", PLAYS);
}

// mitra: implements Factory::traced_runs
#[test]
fn factory_traced() {
    play("Factory::traced_runs", PLAYS);
}

// mitra: implements Factory::equipped_runs
#[test]
fn factory_equipped() {
    play("Factory::equipped_runs", PLAYS);
}

// mitra: implements Factory::robust_runs
#[test]
fn factory_robust() {
    play("Factory::robust_runs", PLAYS);
}
