//! Evals and measurements are checked against the bodies, claims and
//! facts of the model, and never add to them (the user's B and C,
//! 2026-12-23): what the claims of a function with no body force, holds;
//! what they refuse, fails; the rest is left to the system (A031, X024).
//! And a subject's function with neither a body nor a `where` body is an
//! error, M044.

use mitra_lang::agree::{agree, hints, Agreement, Settings};
use mitra_lang::check::check;
use mitra_lang::explain;
use mitra_lang::model::Model;
use mitra_lang::parse::parse;
use mitra_lang::store::{read_store, tied};
use mitra_lang::structure::unsaid;

fn model(text: &str) -> Model {
    let m = parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(check(&m), vec![]);
    m
}

/// How the one test of an evals block, `then` as given, comes out.
fn row(functions: &str, when: &str, then: &str) -> &'static str {
    let m = model(&format!("environment Disk {{ fn read(n: i64) -> r: i64; }} subject App {{ {functions} evals e {{ test t {{ when let r = {when}; then {then}; }} }} }}"));
    let (all, findings) = agree(&m, &Settings::default());
    let of: Vec<_> = all.iter().filter(|a| a.at.to_string() == "App::t").collect();
    let [one] = of.as_slice() else { panic!("{of:?}") };
    let hinted = hints(&all).iter().any(|h| h.code.to_string() == "A031");
    let found: Vec<String> = findings.iter().filter(|f| f.at.to_string() == "App::t").map(|f| f.code.to_string()).collect();
    match one.agreement {
        Agreement::Holds => {
            assert!(!hinted && found.is_empty(), "{found:?}");
            "holds"
        }
        Agreement::Open { .. } => {
            assert!(hinted && found.is_empty(), "{found:?}");
            "open"
        }
        _ => {
            assert_eq!(found, ["A017"]);
            "fails"
        }
    }
}

#[test]
fn a_row_is_read_against_claims() {
    let drive = |claim: &str| format!("fn drive(n: i64, paid: bool) -> r: bool where {{ claim c: {claim}; }}");
    for (claim, want) in [("r == (paid && n > 0)", "holds"), ("n < 1 || !r", "fails"), ("n > 0 || !r", "open")] {
        assert_eq!(row(&drive(claim), "App::drive(1, true)", "r"), want, "{claim}");
    }
    // Numbers, whose values runs only sample: bounds decide.
    let above = "fn above(n: i64) -> r: i64 where { claim c: r > n; }";
    for (then, want) in [("r > 999", "holds"), ("r == 1000", "fails"), ("r == 5000", "open")] {
        assert_eq!(row(above, "App::above(1000)", then), want, "{then}");
    }
    // Through a body, and of the world.
    let twice = "fn next(n: i64) -> r: i64 where { claim c: r == n + 1; } fn twice(n: i64) -> r: i64 { App::next(App::next(n)) }";
    assert_eq!(row(twice, "App::twice(1)", "r == 3"), "holds");
    assert_eq!(row(twice, "App::twice(1)", "r == 4"), "fails");
    assert_eq!(row("", "Disk::read(1)", "r == 4"), "open");
}

#[test]
fn a_bare_function_is_an_error_of_a_subject_only() {
    let found = |text: &str| -> Vec<String> { unsaid(&model(text)).iter().map(|e| format!("{} {}", e.code, e.at)).collect() };
    let none: Vec<String> = vec![];
    assert_eq!(found("subject a { fn f(n: integer) -> r: integer; }"), ["M044 a::f"]);
    assert_eq!(found("subject a { fn f(n: integer) -> r: integer where { } }"), ["M044 a::f"]);
    assert_eq!(found("subject a { fn f(n: integer) -> r: integer { n } }"), none);
    assert_eq!(found("subject a { fn f(n: integer) -> r: integer where { claim c: r > n; } }"), none);
    assert_eq!(found("subject a { fn f(n: integer) -> r: integer where { fact (1) -> 2; } }"), none);
    // A test is no `where` body: it checks the function, and says nothing of it.
    assert_eq!(found("subject a { fn f(n: integer) -> r: integer; evals e { test t { when let r = a::f(1); then r == 2; } } }"), ["M044 a::f"]);
    // What is said of a partial body's `_` is its function's.
    assert_eq!(found("subject a { fn f(n: integer) -> r: integer { if n > 0 { 1 } else { _ } } }"), none);
    assert_eq!(found("environment w { fn f(n: integer) -> r: integer; }"), none);
}

/// `may(7)` measured false: the verdict's code, and whether the measured
/// run counts for or against the claim of `may`.
fn measured(level: &str) -> (Vec<String>, Vec<String>) {
    let text = format!(
        "subject App {{ fn level(user: i64) -> l: i64 {level} fn may(user: i64) -> m: bool where {{ claim c: m == (App::level(user) >= 2); }} }}"
    );
    let ties = "tie App::level at \"src/lib.rs/level\";\ntie App::may at \"src/lib.rs/may\";";
    let m = tied(&model(&text), ties).unwrap().0;
    let (ledger, found) = read_store("s", "measure when App::may(7) then false by \"test:a\";\n", &m, &m.ties).unwrap();
    assert!(found.is_empty(), "{found:?}");
    let e = explain::explain(&m, &ledger, &explain::Settings::default());
    let codes = e.hints.iter().map(|h| h.code.to_string()).chain(e.findings.iter().map(|f| f.code.to_string())).filter(|c| ["X003", "X024"].contains(&c.as_str())).collect();
    let at = e.verdicts.iter().filter(|v| v.at.to_string().starts_with("App::may::c") && format!("{:?}", v.verdict).starts_with("Contradicted")).map(|v| v.at.to_string()).collect();
    (codes, at)
}

#[test]
fn a_measurement_is_read_against_claims() {
    let none: Vec<String> = vec![];
    // The claim of `level` says 7 is below: `false` is what it must give.
    assert_eq!(measured("where { claim low: l < 2; }"), (none.clone(), none.clone()));
    // It allows both: left open.
    assert_eq!(measured("where { claim some: l >= 0; }"), (vec!["X024".to_string()], none.clone()));
    // It refuses `false`: the measurement is against the model.
    let (codes, against) = measured("where { claim high: l >= 5; }");
    assert_eq!(codes, none);
    assert!(!against.is_empty());
}
