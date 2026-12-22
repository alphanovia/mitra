//! End to end tests as asks, and the ladder (the user's A to E,
//! 2026-12-06): a test of an `evals` block no measured run took is asked
//! for (X021), blocking when the project says so; the ladder counts how
//! far the evidence climbs, end to end before cases.

use mitra_lang::check::check;
use mitra_lang::evidence::{Ledger, Measurement};
use mitra_lang::explain::{explain, Ladder, Settings};
use mitra_lang::model::{Model, Path};
use mitra_lang::parse::parse;
use mitra_lang::simulation::Value;

const SIGN: &str = "subject Sign {
    fn sign(n: integer) -> s: integer {
        if n < 0 { 0 - 1 } else { if n == 0 { 0 } else { 1 } }
    } where {
        claim bounded: s >= 0 - 1 && s <= 1;
    }
    evals signs {
        test five { when let s = Sign::sign(5); then s == 1; }
        test minus { when let s = Sign::sign(-3); then s == -1; }
    }
}
";

fn model() -> Model {
    let m = parse(SIGN).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(check(&m), vec![]);
    let ties = "tie Sign::sign at \"src/lib.rs/sign\";\ntie Sign::five at \"tests/signs.rs/five\";\ntie Sign::minus at \"tests/signs.rs/minus\";";
    mitra_lang::store::tied(&m, ties).unwrap().0
}
fn path(p: &str) -> Path {
    Path::to(&p.split("::").collect::<Vec<_>>())
}
fn signed(n: i64, s: i64) -> Measurement {
    Measurement {
        inputs: vec![(path("Sign::sign::n"), Value::Int(n.into()))],
        outputs: vec![(path("Sign::sign::s"), Value::Int(s.into()))],
        seen: true,
        count: 1,
        by: format!("test:sign_{n}"),
        effects: Default::default(),
        world: Default::default(),
    }
}
/// The test `t` run on the system, passing or not.
fn ran(t: &str, ok: bool) -> Measurement {
    Measurement {
        inputs: vec![],
        outputs: vec![(path(&format!("Sign::{t}::ok")), Value::Truth(ok))],
        seen: true,
        count: 1,
        by: format!("test:{t}"),
        effects: Default::default(),
        world: Default::default(),
    }
}
fn ledger(measurements: Vec<Measurement>) -> Ledger {
    Ledger {
        measurements,
        ..Default::default()
    }
}
fn x021(e: &mitra_lang::explain::Explanation) -> Vec<String> {
    e.model
        .asks
        .iter()
        .filter(|a| a.code.to_string() == "X021")
        .map(|a| a.to_string())
        .collect()
}

// mitra: supports explain::end_to_end
#[test]
fn a_test_no_run_took_is_asked_for() {
    let m = model();
    let e = explain(&m, &ledger(vec![]), &Settings::default());
    let asked = x021(&e);
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(asked[0].starts_with("ask[X021]: the test `five` was never run on the system"), "{asked:?}");
    // First of the tests the model asks for.
    assert_eq!(e.model.asks[0].code.to_string(), "X021");
    // One run that took it: asked no more.
    let e = explain(&m, &ledger(vec![ran("five", true)]), &Settings::default());
    assert_eq!(x021(&e).len(), 1);
    assert_eq!(e.e2e, vec![(path("Sign::five"), true), (path("Sign::minus"), false)]);
    // A run of the function alone is no run of the test.
    let e = explain(&m, &ledger(vec![signed(5, 1)]), &Settings::default());
    assert_eq!(x021(&e).len(), 2);
    // Blocking, when the project says so.
    let blocking = Settings { e2e_blocking: true, ..Settings::default() };
    let e = explain(&m, &ledger(vec![]), &blocking);
    assert!(x021(&e)[0].starts_with("ask[X021, blocking]:"), "{:?}", x021(&e));
}

// mitra: supports explain::ladder
#[test]
fn the_ladder_climbs_with_measured_cases() {
    let m = model();
    let e = explain(&m, &ledger(vec![signed(5, 1), ran("five", true)]), &Settings::default());
    let ladder = Ladder::of(&e, 0, Some((3, 0)));
    assert_eq!(
        ladder.to_string(),
        "ladder: clean, tested, consistent, cases 1/3, reviewed 0/0, strong 0/0 (stands on consistent; next: cases)"
    );
    // Both tests run, and every case: up to the reviews.
    let all = vec![signed(5, 1), signed(-3, -1), signed(0, 0), ran("five", true), ran("minus", true)];
    let e = explain(&m, &ledger(all), &Settings::default());
    let ladder = Ladder::of(&e, 0, Some((3, 0)));
    assert_eq!(
        ladder.to_string(),
        "ladder: clean, tested, consistent, cases 3/3, reviewed 0/0, strong 0/0 (stands on strong)"
    );
    // A failed test: the ladder stands on clean only.
    let ladder = Ladder::of(&e, 0, Some((3, 1)));
    assert!(ladder.to_string().ends_with("(stands on clean; next: tested)"), "{ladder}");
}

// The user's choice (2026-12-21, finding 45 J2): a tied test ignored is
// shown, counts neither way, and the ladder stops before `tested`.
// mitra: supports explain::ladder
#[test]
fn an_ignored_tied_test_keeps_the_ladder_below_tested() {
    let m = model();
    let e = explain(&m, &ledger(vec![signed(5, 1)]), &Settings::default());
    let ladder = Ladder::of(&e, 0, Some((3, 0))).ignoring(1);
    assert!(
        ladder.to_string().starts_with("ladder: clean, tested: 1 tied test ignored, consistent"),
        "{ladder}"
    );
    assert!(ladder.to_string().ends_with("(stands on clean; next: tested)"), "{ladder}");
    let ladder = Ladder::of(&e, 0, Some((3, 0))).ignoring(2);
    assert!(ladder.to_string().contains("tested: 2 tied tests ignored"), "{ladder}");
}

const TIMER: &str = "environment Clock {
    fn now() -> t: integer;
}
subject Timer {
    fn left(n: integer) -> r: integer { n - Clock::now() }
    evals timing {
        stub Clock;
        test five { given Clock::now() -> 1; when let r = Timer::left(5); then r == 4; }
    }
}
";

/// Timer's model with the store's `lines` read as its evidence.
fn timed(lines: &[&str]) -> mitra_lang::explain::Explanation {
    let m = parse(TIMER).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(check(&m), vec![]);
    let ties = "tie Timer::left at \"src/lib.rs/left\";\ntie Clock::now at \"src/clock.rs/now\";\ntie Timer::five at \"tests/timer.rs/five\";";
    let text = format!("{ties}\n{}", lines.join("\n"));
    let (ledger, found) = mitra_lang::store::read_store("s", &text, &m, &m.ties).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(found.is_empty(), "{found:?}");
    explain(&m, &ledger, &Settings::default())
}
fn verdict_of(e: &mitra_lang::explain::Explanation, p: &str) -> String {
    let v = e.verdicts.iter().find(|v| v.prop == mitra_lang::judgement::Prop::Named(p.to_string())).unwrap();
    format!("{:?}", v.verdict)
}

/// What ouivibe found (2026-12-22): a test of the code tied to an evals
/// test measures the call its `when` makes, and the model's `then`s read
/// what the system gave; it need not print the evals test's own row.
// mitra: supports explain::end_to_end
#[test]
fn a_tied_test_runs_an_evals_test_by_measuring_its_whens() {
    let ran = "measure given Clock::now() -> 1 when Timer::left(5) then 4 by \"test:timer::five\";";
    let e = timed(&[ran]);
    assert_eq!(verdict_of(&e, "Timer::five"), "Explained");
    assert!(x021(&e).is_empty(), "{:?}", x021(&e));
    // The system gave another value: the test fails on the system.
    let e = timed(&["measure given Clock::now() -> 1 when Timer::left(5) then 3 by \"test:timer::five\";"]);
    assert!(verdict_of(&e, "Timer::five").starts_with("Contradicted"));
    // Another world than the test's: no run of it.
    let e = timed(&["measure given Clock::now() -> 2 when Timer::left(5) then 3 by \"test:timer::five\";"]);
    assert_eq!(x021(&e).len(), 1);
    // A unit test of the same call, not tied to the evals test: a
    // measure of `left`, never the scenario's run.
    let e = timed(&["measure given Clock::now() -> 1 when Timer::left(5) then 4 by \"test:left_works\";"]);
    assert_eq!(x021(&e).len(), 1);
    assert_eq!(verdict_of(&e, "Timer::five"), "Unsupported");
}

/// What a function with no body and no claim gave is said to be read by
/// nothing (X001) only where no evals test run on it read it (found by
/// the evals of Mitra's own parts, 2026-12-22: each line was said unread).
#[test]
fn what_an_evals_test_read_is_not_said_unread() {
    let text = "subject Shout {
    fn loud(t: [~char]) -> l: [~char];
    evals louder { test ab { when let l = Shout::loud(\"ab\"); then l == \"AB\"; } }
}";
    let m = parse(text).unwrap();
    assert_eq!(check(&m), vec![]);
    let ties = "tie Shout::loud at \"src/lib.rs/loud\";\ntie Shout::ab at \"tests/shout.rs/ab\";\n";
    let unread = |measured: &str| -> usize {
        let m = mitra_lang::store::tied(&m, ties).unwrap().0;
        let (l, refused) = mitra_lang::store::read_store("store", measured, &m, &m.ties).unwrap();
        assert_eq!(refused, vec![]);
        let e = explain(&m, &l, &Settings::default());
        e.findings.iter().filter(|f| f.code.to_string() == "X001").count()
    };
    assert_eq!(unread("measure Shout::loud (\"ab\") -> \"AB\" by \"test:ab\";"), 0);
    // Another point of the same run, that the test does not read.
    assert_eq!(unread("measure Shout::loud (\"ab\") -> \"AB\" by \"test:ab\";\nmeasure Shout::loud (\"c\") -> \"C\" by \"test:ab\";"), 1);
    // Another test's: no scenario read it.
    assert_eq!(unread("measure Shout::loud (\"ab\") -> \"AB\" by \"test:other\";"), 1);
}
