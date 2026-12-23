//! A function with no body has its claims read against each other and
//! against what the model says of the functions they call (the user's E,
//! 2026-12-23): where no result keeps them all, A032; a function the
//! model says nothing of is named.

use mitra_lang::parse::parse;
use mitra_lang::search::Settings;
use mitra_lang::together::{together, Said};

/// What is said of `App::f`, with `functions` in `App`.
fn said(functions: &str) -> Said {
    let m = parse(&format!("subject App {{ {functions} }}")).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(mitra_lang::check::check(&m), vec![]);
    let [one] = together(&m, &Settings::default(), Some("App::f")).try_into().unwrap();
    one.said
}

/// Where the claims of `f` clash, and which; none when they do not.
fn clash(functions: &str) -> Option<(String, String)> {
    match said(functions) {
        Said::Clash { call, claims } => {
            let names: Vec<&str> = claims.iter().map(|c| c.trim_start_matches("App::")).collect();
            Some((call, names.join(" ")))
        }
        _ => None,
    }
}

fn at(call: &str, claims: &str) -> Option<(String, String)> {
    Some((call.to_string(), claims.to_string()))
}

#[test]
fn claims_of_two_functions_clash() {
    let f = "fn f(n: integer) -> r: integer where { claim low: r <= App::g(n); claim high: r >= 100; }";
    let g = |claim: &str| format!("{f} fn g(n: integer) -> r: integer where {{ claim c: {claim}; }}");
    assert_eq!(clash(&g("r <= 50")), at("App::f(n)", "f::high f::low g::c"));
    // Only at some inputs: one of them is said.
    let (call, claims) = clash(&g("r <= 50 || n > 3")).unwrap();
    assert!(call.starts_with("App::f(") && claims == "f::high f::low g::c", "{call} {claims}");
    assert_eq!(clash(&g("r <= 150")), None);
}

/// A body, a fact and a range of what the claims call count as much as a
/// claim; a claim that has no part in it is not listed.
#[test]
fn whatever_the_model_says_is_read() {
    let f = "fn f(n: integer) -> r: integer where { claim low: r < App::g(n); claim high: r > 5; claim odd: r != 1000; }";
    assert_eq!(clash(&format!("{f} fn g(n: integer) -> r: integer {{ 3 }}")), at("App::f(n)", "f::high f::low"));
    assert_eq!(clash(&format!("{f} fn g(n: integer) -> r: integer {{ n }}")).map(|c| c.1), at("", "f::high f::low").map(|c| c.1));
    assert!(clash(&format!("{f} fn g(n: integer) -> r: 0..=4 where {{ claim c: true; }}")).is_some());
    let fact = "fn f(n: integer) -> r: bool where { claim same: r == App::g(n); claim not: !r; } fn g(n: integer) -> b: bool where { fact (2) -> true; }";
    assert_eq!(clash(fact), at("App::f(2)", "f::not f::same"));
}

/// Truths, enums and records have all their cases read.
#[test]
fn cases_are_read_whole() {
    let f = |id: &str| format!("fn f(on: bool) -> off: bool where {{ claim not: off != on; claim same: off == App::g(on); }} fn g(on: bool) -> t: bool where {{ claim id: {id}; }}");
    assert_eq!(clash(&f("t == on")), at("App::f(false)", "f::not f::same g::id"));
    assert_eq!(said(&f("t != on")), Said::Kept { inputs: 2, with: ["App::g".to_string()].into() });
}

/// An input the function does not take is no input to read it at.
#[test]
fn only_at_inputs_it_takes() {
    assert_eq!(clash("fn f(n: 0..=9) -> r: integer where { claim c: n >= 0 && n <= 9; }"), None);
    assert_eq!(clash("fn f(n: 0..=9) -> r: 0..=9 where { claim c: r > n; }"), at("App::f(9)", "f -> r: 0..=9 f::c"));
}

/// Numbers are only sampled: no sample allowed is not "none can be".
#[test]
fn no_sample_is_not_told() {
    assert!(matches!(said("fn f(n: integer) -> r: integer where { claim c: r * r == 1522756; }"), Said::Unknown { .. }));
}

/// A claim that calls its own function at another input ends.
#[test]
fn a_law_over_two_inputs_ends() {
    let law = "fn f(n: integer) -> r: integer where { claim up: r <= App::f(n + 1); }";
    assert!(matches!(said(law), Said::Kept { .. }));
    let m = parse(&format!("subject App {{ {law} fn g(n: integer) -> r: integer {{ App::f(n) }} where {{ claim up: r <= App::f(n + 1); }} }}")).unwrap();
    let (all, findings) = mitra_lang::agree::agree(&m, &Default::default());
    assert!(!all.is_empty() && findings.iter().all(|f| f.code.to_string() != "A001"), "{findings:?}");
}

#[test]
fn a_function_nothing_is_said_of_is_named() {
    let m = parse("environment Clock { fn now() -> t: integer; } subject App { fn late() -> b: bool { Clock::now() > 9 } }").unwrap();
    let all = together(&m, &Settings::default(), None);
    let all: Vec<(String, &Said)> = all.iter().map(|t| (t.at.to_string(), &t.said)).collect();
    assert_eq!(all, vec![("Clock::now".to_string(), &Said::Nothing)]);
}
