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
