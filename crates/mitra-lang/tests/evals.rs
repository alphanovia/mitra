//! `fact` and `evals` (the user's design of 2026-12-14,
//! review/evals-draft.md): a fact is a row of its function; each test of
//! an `evals` block is read as a function of the part with its scenario
//! as rows, and is a proposition an ensure rests on.

use mitra_lang::agree::{agree, Settings};
use mitra_lang::check::check;
use mitra_lang::model::Path;
use mitra_lang::parse::parse;

fn findings(text: &str) -> Vec<String> {
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    let errors = check(&model);
    assert!(errors.is_empty(), "{errors:?}");
    agree(&model, &Settings::default()).1.iter().map(|f| f.to_string()).collect()
}

fn refused(text: &str) -> String {
    parse(text).map(|_| "parsed".to_string()).unwrap_or_else(|e| e.to_string())
}

const TIMER: &str = include_str!("../../../examples/evals/model.mitra");

#[test]
fn the_example_holds_on_the_model() {
    assert_eq!(findings(TIMER), Vec::<String>::new());
}

#[test]
fn each_test_is_a_function_with_its_rows_and_facts_are_rows() {
    let model = parse(TIMER).unwrap();
    let timer = model.parts.iter().find(|p| p.name == "Timer").unwrap();
    assert_eq!(timer.tests, ["five", "table", "clock_moved"]);
    let f = |n: &str| timer.functions.iter().find(|f| f.name == n).unwrap();
    assert_eq!(f("twice").examples.len(), 2);
    assert_eq!(f("five").examples.len(), 1);
    assert_eq!(f("table").examples.len(), 3, "one row per line");
    assert_eq!(f("table").takes.len(), 2);
    // The test's given replaced the background's on the same call.
    assert_eq!(f("clock_moved").examples[0].given.0.len(), 1);
    // `from (timing)` is each test of the block.
    let from = &timer.ensures[0].from;
    let paths: Vec<String> = from[0].iter().map(Path::to_string).collect();
    assert_eq!(paths, ["Timer::five", "Timer::table", "Timer::clock_moved"]);
    assert!(mitra_lang::model::props(&model).iter().any(|(at, _)| at.to_string() == "Timer::five"));
}

#[test]
fn a_then_that_fails_is_told_by_its_place() {
    let text = TIMER.replace("rings_after(t, 5);", "rings_after(t, 6);\n            then t > 0;");
    let found = findings(&text);
    assert!(found.iter().any(|f| f.contains("A002") && f.contains("(false, true)") && f.contains("Timer::five")), "{found:?}");
    let text = TIMER.replace("then once Clock::now();", "then exactly 2 Clock::now();");
    let found = findings(&text);
    assert!(found.iter().any(|f| f.contains("A023") && f.contains("Timer::five")), "{found:?}");
}

#[test]
fn a_block_that_cannot_be_read_is_refused() {
    let text = TIMER.replace("test five {", "scenario five {");
    assert!(refused(&text).contains("P027"), "{}", refused(&text));
    let text = TIMER.replace("(1, 101), (2, 102)", "(1, 101), (2)");
    assert!(refused(&text).contains("P027"), "{}", refused(&text));
}

#[test]
fn a_context_the_block_does_not_give_is_refused() {
    let text = TIMER.replace("rings_after(t, 5);", "rings_after(t);");
    let said = refused(&text);
    assert!(said.contains("P028") && said.contains("takes 2 values, and is given 1"), "{said}");
    let text = TIMER.replace("rings_after(t, 5);", "rung(t, 5);");
    let said = refused(&text);
    assert!(said.contains("P028") && said.contains("`rung` is no context"), "{said}");
}

#[test]
fn how_a_world_is_played_is_kept_per_test() {
    let model = parse(TIMER).unwrap();
    let timer = model.parts.iter().find(|p| p.name == "Timer").unwrap();
    assert!(timer.worlds.iter().all(|(_, env, w)| env == "Clock" && *w == mitra_lang::model::World::Stub));
    assert_eq!(timer.worlds.len(), 3, "one per test");
}

#[test]
fn a_live_world_needs_no_value_on_the_model() {
    let text = TIMER.replace("stub Clock;", "live Clock;").replace("given Clock::now() -> 100;", "");
    let found = findings(&text);
    // `clock_moved` gives its own clock; the others need the live one.
    assert!(!found.iter().any(|f| f.contains("A014")), "{found:?}");
    let text = TIMER.replace("given Clock::now() -> 100;", "");
    let found = findings(&text);
    assert!(found.iter().any(|f| f.contains("A014")), "a stub needs its givens: {found:?}");
}

#[test]
fn only_an_environment_is_played() {
    let text = TIMER.replace("stub Clock;", "stub Timer;");
    let model = parse(&text).unwrap();
    let errors = check(&model);
    assert!(errors.iter().any(|e| e.to_string().contains("M040")), "{errors:?}");
}

#[test]
fn a_replay_reads_its_recording_from_the_project() {
    use mitra_lang::parse::{load, Project};
    let text = TIMER.replace("stub Clock;", "replay Clock from \"clock.values\";").replace("given Clock::now() -> 100;", "");
    let data = vec![("rec/clock.values".to_string(), "// recorded\nClock::now() -> 100;\n".to_string())];
    let model = load(&text, &Project { files: vec![], data, model: None }, &Default::default()).unwrap_or_else(|e| panic!("{}", e.error));
    let found: Vec<String> = agree(&model, &Settings::default()).1.iter().map(|f| f.to_string()).collect();
    assert_eq!(found, Vec::<String>::new());
    let none = load(&text, &Project { files: vec![], data: vec![], model: None }, &Default::default());
    assert!(none.is_err_and(|e| e.error.to_string().contains("no data file `clock.values`")));
    let wrong = vec![("clock.values".to_string(), "Disk::read() -> 1;".to_string())];
    let said = load(&text, &Project { files: vec![], data: wrong, model: None }, &Default::default());
    assert!(said.is_err_and(|e| e.error.to_string().contains("which the replay does not name")));
}

/// Gap 21: under `i64`, a test with two `then` lines is a tuple of
/// comparisons whose literals take the `i64` beside them, as do a call's
/// and a `let`'s; it was P004, "the type of item 0 cannot be told".
#[test]
fn two_thens_under_a_machine_integer_check() {
    let text = "environment Clock {
    fn now() -> t: i64;
}
subject Timer {
    fn later(d: i64) -> t: i64 { Clock::now() + d }
    fn pair(x: i64) -> r: (bool, bool) { let t = x / 2; (t == 5, !(t < 0) && t <= 2 * 3) }
    evals timing {
        stub Clock;
        test five {
            given Clock::now() -> 100;
            when let t = Timer::later(5);
            then t == 105;
            then t > 100;
        }
    }
}
";
    assert_eq!(findings(text), Vec::<String>::new());
}
