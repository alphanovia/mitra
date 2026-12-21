//! End to end examples as asks, and the ladder (the user's A to E,
//! 2026-12-06): an example of the model no measured run took is asked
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
}
examples {
    when Sign::sign(5) then 1
}
examples {
    when Sign::sign(-3) then -1
}
";

fn model() -> Model {
    let m = parse(SIGN).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(check(&m), vec![]);
    mitra_lang::store::tied(&m, "tie Sign::sign at \"src/lib.rs/sign\";").unwrap().0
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
fn an_example_no_run_took_is_asked_for() {
    let m = model();
    let e = explain(&m, &ledger(vec![]), &Settings::default());
    let asked = x021(&e);
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(asked[0].starts_with("ask[X021]: end to end example 0 of the model was never run on the system"), "{asked:?}");
    assert!(asked[0].contains("= help: a test of the system: when Sign::sign(5) then 1"), "{asked:?}");
    // First of the tests the model asks for.
    assert_eq!(e.model.asks[0].code.to_string(), "X021");
    // One run that took it and agreed: asked no more.
    let e = explain(&m, &ledger(vec![signed(5, 1)]), &Settings::default());
    assert_eq!(x021(&e).len(), 1);
    assert_eq!(e.e2e, vec![(path("examples::0"), true), (path("examples::1"), false)]);
    // A run at its input that gave something else did not agree.
    let e = explain(&m, &ledger(vec![signed(5, 0)]), &Settings::default());
    assert_eq!(x021(&e).len(), 2);
    // Blocking, when the project says so.
    let blocking = Settings { e2e_blocking: true, ..Settings::default() };
    let e = explain(&m, &ledger(vec![]), &blocking);
    assert!(x021(&e)[0].starts_with("ask[X021, blocking]:"), "{:?}", x021(&e));
}

// mitra: supports explain::ladder
#[test]
fn the_ladder_climbs_with_end_to_end_runs() {
    let m = model();
    let e = explain(&m, &ledger(vec![signed(5, 1)]), &Settings::default());
    let ladder = Ladder::of(&e, 0, Some((3, 0)));
    assert_eq!(
        ladder.to_string(),
        "ladder: clean, tested, consistent, e2e 1/2, cases 1/3, reviewed 0/0 (stands on consistent; next: e2e)"
    );
    // Both examples run, and every case: up to the reviews.
    let all = vec![signed(5, 1), signed(-3, -1), signed(0, 0)];
    let e = explain(&m, &ledger(all), &Settings::default());
    let ladder = Ladder::of(&e, 0, Some((3, 0)));
    assert_eq!(
        ladder.to_string(),
        "ladder: clean, tested, consistent, e2e 2/2, cases 3/3, reviewed 0/0 (stands on reviewed)"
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
