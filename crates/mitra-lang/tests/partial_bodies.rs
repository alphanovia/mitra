//! Partial bodies (the user's topic 2, A to F, 2026-11-30): `_` in a body
//! is some value of its type. Each is a value of the inputs; a claim holds
//! when it holds whatever the `_` give; a row, or a caller's `given`,
//! holds when some values of them give it (A002, A027 when none does).

use mitra_lang::agree::{agree, Settings};
use mitra_lang::check::check;
use mitra_lang::parse::parse;

fn findings(text: &str) -> Vec<String> {
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    let errors = check(&model);
    assert!(errors.is_empty(), "{errors:?}");
    agree(&model, &Settings::default())
        .1
        .iter()
        .map(|f| f.to_string())
        .collect()
}

fn refused(text: &str) -> String {
    parse(text).map(|_| "parsed".to_string()).unwrap_or_else(|e| e.to_string())
}

const WHO: &str = "subject enum Role { Owner, Guest, Stranger }
subject record Person { role: Role }
subject Identity {
    record { }
    fn who(recognised: bool, n: integer) -> p: Person {
        if recognised { Person { role: _ } } else { Person { role: Role::Stranger } }
    } where {
        claim unvouched: recognised || p.role == Role::Stranger;
        fact (true, 1) -> Person { role: Role::Owner }; fact (false, 1) -> Person { role: Role::Stranger };
    }
    fn opens(recognised: bool) -> o: bool { who(recognised, 1).role == Role::Owner } where {
        claim stranger_shut: recognised || !o;
        fact given Identity::who(true, 1) -> Person { role: Role::Owner } when (true) then true;
    }
}";

#[test]
fn a_claim_holds_whatever_the_holes_give() {
    assert!(findings(WHO).is_empty(), "{:?}", findings(WHO));
}

#[test]
fn a_claim_that_rests_on_a_hole_names_it() {
    let found = findings(&WHO.replace(
        "claim unvouched: recognised || p.role == Role::Stranger;",
        "claim owner: !recognised || p.role == Role::Owner;",
    ));
    assert!(
        found.iter().any(|f| f.contains("A007") && f.contains("claim `owner`") && f.contains("rests on what the body's `_` gives") && f.contains("Identity::who._1")),
        "{found:?}"
    );
}

#[test]
fn a_row_no_hole_can_give_is_contradicted() {
    let found = findings(&WHO.replace("(false, 1) -> Person { role: Role::Stranger }", "(false, 1) -> Person { role: Role::Owner }"));
    assert!(found.iter().any(|f| f.contains("A002") && f.contains("fact 1")), "{found:?}");
    // Through an `if _`: no value of the hole gives `Ok(2)`.
    let found = findings(
        "subject S {
    use Result from \"std\";
    record { }
    fn g(b: bool) -> r: Result<integer, bool> { if _ { Result::Ok(1) } else { Result::Err(_) } } where {
        fact (true) -> Ok(1); fact (false) -> Ok(2);
    }
}",
    );
    assert!(
        found.iter().any(|f| f.contains("A002") && f.contains("whatever its `_` give") && f.contains("never Ok(2)")),
        "{found:?}"
    );
    assert!(!found.iter().any(|f| f.contains("fact 0")), "{found:?}");
}

#[test]
fn a_given_the_partial_body_cannot_give_counts_against() {
    let found = findings(&WHO.replace(
        "given Identity::who(true, 1) -> Person { role: Role::Owner } when (true) then true",
        "given Identity::who(false, 1) -> Person { role: Role::Owner } when (false) then true",
    ));
    assert!(
        found.iter().any(|f| f.starts_with("finding[A027]") && f.contains("whatever its `_` give, it gives Person { role: Role::Stranger }")),
        "{found:?}"
    );
}

#[test]
fn the_same_inputs_give_the_same_hole() {
    // Two calls at one input are one value: `who(r, 1) == who(r, 1)`.
    let found = findings(&WHO.replace(
        "claim stranger_shut: recognised || !o;",
        "claim stranger_shut: recognised || !o;\n        claim same: Identity::who(recognised, 1) == Identity::who(recognised, 1);",
    ));
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_hole_whose_type_nothing_tells_is_refused() {
    let said = refused("subject S { record { } fn f(n: integer) -> b: bool { _ == _ } }");
    assert!(said.contains("P009") && said.contains("`_`"), "{said}");
}

/// The claims of `found` in src/holes.mitra, of a row and of a given in a
/// caller's row, on bodies whose holes have few values, each tried, or
/// more than are tried.
#[test]
fn a_row_of_a_partial_body_is_against_it_only_when_no_hole_can_give_it() {
    // The body, whether a hole of it is only sampled, and the values it can
    // give among those asked for.
    let bodies: [(&str, bool, fn(i64) -> bool); 5] = [
        ("if _ { 1 } else { 2 }", false, |r| r == 1 || r == 2),
        ("if _ { 1 } else { if _ { 2 } else { 3 } }", false, |r| (1..=3).contains(&r)),
        ("if n == 0 { 5 } else { if _ { 1 } else { 2 } }", false, |r| r == 5),
        ("n + _", true, |_| true),
        ("n + 2 * _", true, |r| r % 2 == 0),
    ];
    let mut met = std::collections::BTreeSet::new();
    for (body, sampled, can) in bodies {
        for r in [-3, 0, 1, 2, 3, 5, 6, 1000, 1001] {
            let row = findings(&format!("subject S {{ fn g(n: integer) -> r: integer {{ {body} }} where {{ fact (0) -> {r}; }} }}"));
            let given = findings(&format!("subject S {{ fn g(n: integer) -> r: integer {{ {body} }} fn h(n: integer) -> r: integer {{ g(n) }} where {{ fact given S::g(0) -> {r} when (0) then {r}; }} }}"));
            for (found, against) in [(&row, "A002"), (&given, "A027")] {
                let wrong = found.iter().any(|f| f.contains(against));
                let unknown = found.iter().any(|f| f.contains("A007"));
                let holds = !wrong && !unknown;
                // found::holds_shown, found::some_give (when no hole is sampled)
                assert!(!holds || can(r), "{body} -> {r}: {found:?}");
                assert!(sampled || !can(r) || holds, "{body} -> {r}: {found:?}");
                // found::sampled_not_against, found::none_can
                assert!(!sampled || !wrong, "{body} -> {r}: {found:?}");
                assert!(sampled || can(r) || wrong, "{body} -> {r}: {found:?}");
                met.insert((against, holds, wrong));
            }
        }
    }
    // Each held, against and unknown, of a row and of a given.
    assert_eq!(met.len(), 6, "{met:?}");
}
