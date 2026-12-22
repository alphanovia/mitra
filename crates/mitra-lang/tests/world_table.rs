//! A measured run that calls the world more than once (the user's A and
//! B, 2026-12-06): what the environment gave a run is a table, as a
//! model's `given` is, each call read by its arguments. The same call
//! with the same answer is one row; with two answers, R016, since
//! answers in turn are not read yet.

use mitra_lang::check::check;
use mitra_lang::explain::{explain, Settings, Verdict};
use mitra_lang::model::{Model, Path};
use mitra_lang::parse::parse;
use mitra_lang::simulation::Value;
use mitra_lang::store::{print_store, read_store};

const MODEL: &str = "environment Clock {
    fn hour(d: integer) -> h: integer;
    fn tide(d: integer) -> t: integer;
    fn size(t: Tree) -> n: integer;
}
subject Tree {
    record { leaves: integer, name: [~char] }
}
subject Day {
    use Clock::hour;
    fn span(a: integer, b: integer) -> s: integer { hour(b) - hour(a) }
    evals spanning {
        stub Clock;
        test eight {
            given Clock::hour(1) -> 9, Clock::hour(2) -> 17;
            when let s = Day::span(1, 2);
            then s == 8;
        }
    }
}
";

const TIES: &str = "tie Clock::hour at \"lab/clock\";
tie Clock::tide at \"lab/tide\";
tie Clock::size at \"lab/size\";
tie Tree at \"lab/tree\";
tie Day::span at \"src/lib.rs/span\";
tie Day::eight at \"tests/day.rs/eight\";";

fn model() -> Model {
    let m = parse(MODEL).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(check(&m), vec![]);
    mitra_lang::store::tied(&m, TIES).unwrap().0
}

fn read(store: &str) -> (mitra_lang::evidence::Ledger, Vec<String>) {
    let m = model();
    let (ledger, findings) = read_store("s", store, &m, &m.ties).unwrap();
    (ledger, findings.iter().map(|f| f.to_string()).collect())
}

fn int(n: i64) -> Value {
    Value::Int(n.into())
}

// mitra: supports explain::end_to_end
#[test]
fn a_function_called_at_two_points_is_a_table() {
    let store = "measure given Clock::hour(1) -> 9, Clock::hour(2) -> 17 when Day::span(1, 2) then 8 by \"test:a\";\n";
    let (ledger, findings) = read(store);
    assert_eq!(findings, Vec::<String>::new());
    let m = &ledger.measurements[0];
    // The run's own inputs as ports; the world as a table, a row a call.
    assert_eq!(m.inputs.len(), 2, "{:?}", m.inputs);
    assert_eq!(m.world.0, vec![("Clock::hour".to_string(), vec![int(1)], int(9)), ("Clock::hour".to_string(), vec![int(2)], int(17)),]);
    // Printed back as read.
    assert_eq!(print_store(&ledger), store);
    // Nothing left unread.
    let e = explain(&model(), &ledger, &Settings::default());
    let shown: Vec<String> = e.findings.iter().map(|f| f.to_string()).collect();
    assert!(shown.iter().all(|f| !f.contains("X004") && !f.contains("X005")), "{shown:?}");
    // The test, run on the system in the same world: taken.
    let store = "measure given Clock::hour(1) -> 9, Clock::hour(2) -> 17 when Day::eight() then true by \"test:a\";\n";
    let (ledger, findings) = read(store);
    assert_eq!(findings, Vec::<String>::new());
    let e = explain(&model(), &ledger, &Settings::default());
    assert_eq!(e.e2e, vec![(Path::to(&["Day", "eight"]), true)]);
    assert!(e.verdicts.iter().all(|v| !matches!(v.verdict, Verdict::Contradicted { .. })));
}

#[test]
fn a_table_that_disagrees_is_a_contradiction() {
    let (ledger, findings) = read("measure given Clock::hour(1) -> 9, Clock::hour(2) -> 17 when Day::eight() then false by \"test:a\";");
    assert_eq!(findings, Vec::<String>::new());
    let e = explain(&model(), &ledger, &Settings::default());
    // Run on the system, and failed there.
    assert_eq!(e.e2e, vec![(Path::to(&["Day", "eight"]), true)]);
    assert!(e.verdicts.iter().any(|v| matches!(v.verdict, Verdict::Contradicted { .. })));
}

#[test]
fn the_same_call_with_the_same_answer_is_one_row() {
    let (ledger, findings) = read("measure given Clock::hour(1) -> 9, Clock::hour(1) -> 9 when Day::span(1, 1) then 0 by \"test:a\";");
    assert_eq!(findings, Vec::<String>::new());
    let m = &ledger.measurements[0];
    // One point: its ports, as before.
    assert!(m.world.0.is_empty(), "{:?}", m.world);
    assert_eq!(m.inputs.len(), 4, "{:?}", m.inputs);
}

#[test]
fn the_same_call_with_two_answers_is_refused() {
    let (ledger, findings) = read("measure given Clock::hour(1) -> 9, Clock::hour(1) -> 10 when Day::span(1, 1) then 1 by \"test:a\";");
    assert!(ledger.measurements.is_empty());
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(
        findings[0].contains("finding[R016]")
            && findings[0].contains("`Clock::hour(1)` gave two answers to the same call, 9 then 10: answers in turn are not read yet"),
        "{findings:?}"
    );
}

#[test]
fn a_row_nothing_reads_is_said() {
    let (ledger, findings) =
        read("measure given Clock::hour(1) -> 9, Clock::hour(2) -> 17, Clock::tide(1) -> 3, Clock::tide(2) -> 4 when Day::span(1, 2) then 8 by \"test:a\";");
    assert_eq!(findings, Vec::<String>::new());
    let e = explain(&model(), &ledger, &Settings::default());
    let unread: Vec<String> = e.findings.iter().map(|f| f.to_string()).filter(|f| f.contains("X005")).collect();
    assert_eq!(unread.len(), 2, "{unread:?}");
    assert!(unread[0].contains("`Clock::tide(1) -> 3` is given, and nothing this measurement measures reads it"), "{unread:?}");
}

#[test]
fn two_answers_at_arguments_known_in_part_cannot_be_told_apart() {
    let m = model();
    let text = "measure given Clock::size(Tree { leaves: 1, .. }) -> 1, Clock::size(Tree { leaves: 1, .. }) -> 2 when Day::span(1, 1) then 0 by \"test:a\";";
    let (ledger, findings) = mitra_lang::store::read_printed("t", text, &m, &m.ties).unwrap_or_else(|e| panic!("{e:?}"));
    let shown: Vec<String> = findings.iter().map(|f| f.to_string()).collect();
    assert!(ledger.measurements.is_empty(), "{shown:?}");
    assert!(
        shown.iter().any(|f| f.contains("finding[R016]") && f.contains("and its arguments are known only in part: the two calls cannot be told apart")),
        "{shown:?}"
    );
}
