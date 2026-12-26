//! Mitra's own runs as evidence (the user's A to I, 2026-12-05), and
//! named steps (B'): what check and mc say of the model stays in the
//! model column; a claim the model proves lends to the system only once
//! a measured run, agreeing, took each case of its function; the model
//! asks for the tests to write; a review that names no test and no tie
//! counts for the model only.

use mitra_lang::agree::{agree, Agreement, Settings as AgreeSettings};
use mitra_lang::check::check;
use mitra_lang::columns::Said;
use mitra_lang::evidence::{Ledger, Measurement, Review};
use mitra_lang::explain::{explain, Explanation, Settings, Source, Verdict, PATH};
use mitra_lang::judgement::Prop;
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
";

fn model(text: &str) -> Model {
    let m = parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(check(&m), vec![], "{text}");
    // A measurement is always through a tie.
    match text.contains("Sign") {
        true => mitra_lang::store::tied(&m, "tie Sign::sign at \"src/lib.rs/sign\";").unwrap().0,
        false => m,
    }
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
fn ledger(measurements: Vec<Measurement>, reviews: Vec<Review>) -> Ledger {
    Ledger {
        ties: vec![],
        measurements,
        reviews,
        ..Default::default()
    }
}
fn column<'e>(e: &'e Explanation, at: &str) -> &'e mitra_lang::columns::Column {
    e.model
        .columns
        .iter()
        .find(|c| c.at.to_string() == at)
        .unwrap_or_else(|| panic!("no `{at}` in {:?}", e.model.columns))
}
fn system<'e>(e: &'e Explanation, at: &str) -> &'e Verdict {
    &e.verdicts
        .iter()
        .find(|v| v.prop == Prop::Named(at.to_string()))
        .unwrap_or_else(|| panic!("no verdict on `{at}`"))
        .verdict
}
fn asked(e: &Explanation, code: &str) -> usize {
    e.model.asks.iter().filter(|a| a.code.to_string() == code).count()
}

#[test]
fn a_proof_in_the_model_stays_in_the_model() {
    let e = explain(&model(SIGN), &ledger(vec![], vec![]), &Settings::default());
    let c = column(&e, "Sign::sign::bounded");
    assert_eq!(c.said, Said::Proved, "{c:?}");
    assert!(c.by.contains(&"check".to_string()) && c.by.contains(&"mc".to_string()), "{c:?}");
    let cases = c.cases.as_ref().unwrap();
    assert_eq!((cases.read, cases.measured, cases.whole), (3, 0, true));
    assert!(!c.lent);
    // Nothing measured the system: the model's proof moves nothing there.
    assert_eq!(system(&e, "Sign::sign::bounded"), &Verdict::Unsupported);
    // Each of the three cases, a test to write, with its row.
    assert_eq!(asked(&e, "X017"), 3, "{:?}", e.model.asks);
    assert!(e.model.asks.iter().all(|a| a.line.starts_with("when Sign::sign(")), "{:?}", e.model.asks);
}

#[test]
fn a_proof_lends_to_the_system_once_each_case_is_measured_agreeing() {
    let m = model(SIGN);
    // Two cases of three measured: nothing lent, one test asked.
    let e = explain(&m, &ledger(vec![signed(-5, -1), signed(7, 1)], vec![]), &Settings::default());
    let c = column(&e, "Sign::sign::bounded");
    assert_eq!(c.cases.as_ref().map(|c| c.measured), Some(2));
    assert!(!c.lent);
    // The claim stands on the two runs alone.
    assert_eq!(system(&e, "Sign::sign::bounded"), &Verdict::Explained);
    assert!(!e.sources.keys().any(|t| t.by == PATH), "{:?}", e.sources);
    assert_eq!(asked(&e, "X017"), 1);
    // All three: lent too, its proof.
    let e = explain(&m, &ledger(vec![signed(-5, -1), signed(0, 0), signed(7, 1)], vec![]), &Settings::default());
    let c = column(&e, "Sign::sign::bounded");
    assert!(c.lent, "{c:?}");
    assert!(e.sources.values().any(|s| *s == Source::Lent), "{:?}", e.sources);
    assert_eq!(system(&e, "Sign::sign::bounded"), &Verdict::Explained);
    assert_eq!(asked(&e, "X017"), 0);
    // A run the system got wrong lends nothing at its case.
    let e = explain(&m, &ledger(vec![signed(-5, -1), signed(0, 1), signed(7, 1)], vec![]), &Settings::default());
    assert!(!column(&e, "Sign::sign::bounded").lent);
    // With the runs off, no column and nothing lent.
    let off = Settings { runs: false, ..Settings::default() };
    let e = explain(&m, &ledger(vec![signed(-5, -1), signed(0, 0), signed(7, 1)], vec![]), &off);
    assert!(e.model.columns.is_empty());
    assert!(!e.sources.keys().any(|t| t.by == PATH), "{:?}", e.sources);
}

fn sign_reviewed() -> Review {
    Review {
        prop: path("Sign::sign"),
        from: None,
        holds: true,
        by: "human:ana".to_string(),
        seeing: vec![],
        pin: None,
    }
}

/// Finding 45 Y5: the model's proof needs no review of a tie, and nor
/// does the system's verdict once a run agrees; a review of the tie with
/// no run says nothing of the claim.
#[test]
fn a_tie_review_is_for_the_system_only() {
    let m = model(SIGN);
    let all = || vec![signed(-5, -1), signed(0, 0), signed(7, 1)];
    let of = |ms: Vec<Measurement>, rs: Vec<Review>| {
        let e = explain(&m, &ledger(ms, rs), &Settings::default());
        // Proved, whatever was measured or reviewed.
        assert_eq!(column(&e, "Sign::sign::bounded").said, Said::Proved);
        system(&e, "Sign::sign::bounded").clone()
    };
    // The tie alone reviewed: not of the system.
    assert_eq!(of(vec![], vec![sign_reviewed()]), Verdict::Unsupported);
    // Measured, the tie reviewed or not: explained.
    assert_eq!(of(all(), vec![]), Verdict::Explained);
    assert_eq!(of(all(), vec![sign_reviewed()]), Verdict::Explained);
    // A review that says the tie does not hold lifts nothing.
    let not = Review { holds: false, ..sign_reviewed() };
    assert_ne!(of(all(), vec![not]), Verdict::Explained);
    // One run of a case agrees, another does not: that case lends nothing,
    // and nor when the other is a check that failed.
    for seen in [true, false] {
        let mut other = signed(8, if seen { 0 } else { 1 });
        other.seen = seen;
        let mut ms = all();
        ms.push(other);
        let e = explain(&m, &ledger(ms, vec![sign_reviewed()]), &Settings::default());
        let c = column(&e, "Sign::sign::bounded");
        assert!(!c.lent, "{seen}: {c:?}");
        assert_eq!(c.cases.as_ref().map(|c| c.measured), Some(2));
        // Not lent; the claim is not broken by what was seen all the same.
        assert!(!e.sources.values().any(|s| *s == Source::Lent), "{seen}");
    }
}

/// What a claim's function calls is tied too: with their ties reviewed or
/// not, runs that agree hold the claim.
#[test]
fn a_lent_claim_stands_with_the_ties_of_what_its_function_calls() {
    let m = model(&SIGN.replace("subject Sign {", "subject Sign {
    fn neg(n: integer) -> m: integer { 0 - n }").replace("{ 0 - 1 }", "{ Sign::neg(1) }"));
    let m = mitra_lang::store::tied(&m, "tie Sign::neg at \"src/lib.rs/neg\";").unwrap().0;
    let all = vec![signed(-5, -1), signed(0, 0), signed(7, 1)];
    let neg = Review { prop: path("Sign::neg"), ..sign_reviewed() };
    let e = explain(&m, &ledger(all.clone(), vec![sign_reviewed()]), &Settings::default());
    assert_eq!(system(&e, "Sign::sign::bounded"), &Verdict::Explained);
    let e = explain(&m, &ledger(all, vec![sign_reviewed(), neg]), &Settings::default());
    assert_eq!(system(&e, "Sign::sign::bounded"), &Verdict::Explained);
}

/// A promise on a proved claim, and on what `also` adds.
fn promised(also: &str, tests: &str) -> Model {
    model(&SIGN.replace("subject Sign {", &format!("environment Clock {{ fn now() -> t: integer; }}
subject Sign {{
    ensure small: \"a sign is small\" from ({also});
    ensure again: \"it stays small\" from (small);
    evals runs {{ {tests} }}")))
}
const SEVEN: &str = "test seven { when let s = Sign::sign(7); then s == 1; }";

/// Finding 45 Y5: a test beside a proof does not hide it.
#[test]
fn a_test_beside_a_proof_does_not_hide_it() {
    let said = |also: &str, tests: &str| {
        let e = explain(&promised(also, tests), &ledger(vec![], vec![]), &Settings::default());
        // The model moves nothing of the system.
        assert_eq!(system(&e, "Sign::small"), &Verdict::Unsupported);
        assert_eq!(column(&e, "Sign::small").said, column(&e, "Sign::again").said);
        column(&e, "Sign::small").clone()
    };
    // Its test holds in the model: proved, by the claim.
    assert_eq!(said("sign::bounded, seven", SEVEN).said, Said::Proved);
    // A test only the system can run is said, and is not of the model.
    let live = "live Clock; test later { when let s = Sign::sign(Clock::now()); then s == 1; }";
    let c = said("sign::bounded, later", live);
    assert_eq!(c.said, Said::Proved);
    assert!(c.by.contains(&"left to the system: Sign::later".to_string()), "{c:?}");
    // Tests alone prove nothing: true on their rows, or not told.
    assert!(matches!(said("seven", SEVEN).said, Said::Read { paths: 1, .. }));
    assert!(matches!(said("later", live).said, Said::Unknown { .. }));
    // A test that fails in the model breaks the promise there.
    let wrong = SEVEN.replace("s == 1", "s == 0");
    assert!(matches!(said("sign::bounded, seven", &wrong).said, Said::Contradicted { .. }));
}

/// Finding 45 Y5: nor does a review of the promise itself, nor a require
/// that names it.
#[test]
fn a_review_or_a_require_does_not_hide_a_proof() {
    let text = format!("{}subject Use {{
    require small: Sign::small;
    require calm: \"the world is calm\";
    ensure near: \"it is near\" from (small);
    ensure told: \"it is near when calm\" from (small, calm);
}}
", SIGN.replace("subject Sign {", "subject Sign {
    ensure small: \"a sign is small\" from (sign::bounded);"));
    let read = Review { prop: path("Sign::small"), ..sign_reviewed() };
    let e = explain(&model(&text), &ledger(vec![], vec![read]), &Settings::default());
    assert_eq!(column(&e, "Sign::small").said, Said::Proved);
    assert_eq!(column(&e, "Use::near").said, Said::Proved);
    // What the world must give, no run of the model shows.
    assert!(matches!(column(&e, "Use::told").said, Said::Unknown { .. }));
}

#[test]
fn a_model_broken_is_said_in_the_model_with_its_row() {
    let broken = SIGN.replace("s >= 0 - 1 &&", "s >= 0 &&");
    let e = explain(&model(&broken), &ledger(vec![], vec![]), &Settings::default());
    let c = column(&e, "Sign::sign::bounded");
    assert!(matches!(&c.said, Said::Contradicted { .. }), "{c:?}");
    // The counterexample: a test to keep once the model is fixed.
    assert_eq!(asked(&e, "X018"), 1, "{:?}", e.model.asks);
    // The system was not measured: its verdict does not move.
    assert_eq!(system(&e, "Sign::sign::bounded"), &Verdict::Unsupported);
}

#[test]
fn a_review_naming_no_test_and_no_tie_counts_for_the_model() {
    let read = Review {
        prop: path("Sign::sign::bounded"),
        from: None,
        holds: true,
        by: "human:ana".to_string(),
        seeing: vec![],
        pin: None,
    };
    let e = explain(&model(SIGN), &ledger(vec![], vec![read.clone()]), &Settings::default());
    assert_eq!(e.model_reviews, vec![0]);
    assert!(column(&e, "Sign::sign::bounded").by.contains(&"review by human:ana".to_string()));
    assert_eq!(system(&e, "Sign::sign::bounded"), &Verdict::Unsupported);
    // Seeing a test: of the system.
    let seeing = Review {
        seeing: vec!["test:sign_7".to_string()],
        pin: None,
        ..read
    };
    let e = explain(&model(SIGN), &ledger(vec![], vec![seeing]), &Settings::default());
    assert!(e.model_reviews.is_empty());
    assert_eq!(system(&e, "Sign::sign::bounded"), &Verdict::Explained);
}

const COUNTER: &str = "subject Counter {
    fn start() -> s: integer { 0 }
    fn step(s: integer, up: bool) -> t: integer {
        if up && s < 2 { s + 1 } else { s }
    } where {
        steps from start;
        claim capped: t <= 2;
    }
}
";

fn over_steps(text: &str) -> Vec<Agreement> {
    let m = model(text);
    let (agreed, _) = agree(&m, &AgreeSettings::default());
    agreed
        .into_iter()
        .filter(|a| a.against.starts_with("claim `capped`"))
        .map(|a| a.agreement)
        .collect()
}

#[test]
fn a_step_claim_is_read_over_steps_from_its_start() {
    // Of any one call it is false (s = 5): from the start, it holds.
    assert_eq!(over_steps(COUNTER), vec![Agreement::Holds]);
    // A step that goes one past: false on the third step, with the row.
    let past = over_steps(&COUNTER.replace("s < 2", "s < 3"));
    assert!(matches!(&past[..], [Agreement::Wrong { why, .. }] if why.contains("up1 = true")), "{past:?}");
    // In the model column, and an invariant to test of the code.
    let e = explain(&model(COUNTER), &ledger(vec![], vec![]), &Settings::default());
    let c = column(&e, "Counter::step::capped");
    assert_eq!(c.said, Said::Proved, "{c:?}");
    assert!(c.by.iter().any(|b| b.contains("over 3 steps")), "{c:?}");
    assert_eq!(asked(&e, "X020"), 1, "{:?}", e.model.asks);
}

#[test]
fn a_step_that_does_not_fit_is_refused() {
    let one_input = COUNTER.replace("fn step(s: integer, up: bool)", "fn step(s: integer)").replace("up && ", "");
    let m = parse(&one_input).unwrap();
    let errors: Vec<String> = check(&m).iter().map(|e| e.to_string()).collect();
    assert!(errors.iter().any(|e| e.contains("M039") && e.contains("two inputs")), "{errors:?}");
    let no_start = COUNTER.replace("steps from start;", "steps from begin;");
    let m = parse(&no_start).unwrap();
    let errors: Vec<String> = check(&m).iter().map(|e| e.to_string()).collect();
    assert!(errors.iter().any(|e| e.contains("M039")), "{errors:?}");
    let twice = COUNTER.replace("steps from start;", "steps from start; steps from start;");
    assert!(format!("{:?}", parse(&twice).unwrap_err()).contains("written once"));
}

