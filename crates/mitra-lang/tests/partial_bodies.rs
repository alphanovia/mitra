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
        examples { (true, 1) -> Person { role: Role::Owner }, (false, 1) -> Person { role: Role::Stranger } }
    }
    fn opens(recognised: bool) -> o: bool { who(recognised, 1).role == Role::Owner } where {
        claim stranger_shut: recognised || !o;
        examples { given Identity::who(true, 1) -> Person { role: Role::Owner } when (true) then true }
    }
}";

// mitra: supports holes::claims_for_every
#[test]
fn a_claim_holds_whatever_the_holes_give() {
    assert!(findings(WHO).is_empty(), "{:?}", findings(WHO));
}

// mitra: supports holes::claims_for_every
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

// mitra: supports holes::rows_for_some
#[test]
fn a_row_no_hole_can_give_is_contradicted() {
    let found = findings(&WHO.replace("(false, 1) -> Person { role: Role::Stranger }", "(false, 1) -> Person { role: Role::Owner }"));
    assert!(found.iter().any(|f| f.contains("A002") && f.contains("example 1")), "{found:?}");
    // Through an `if _`: no value of the hole gives `Ok(2)`.
    let found = findings(
        "subject S {
    use Result from \"std\";
    record { }
    fn g(b: bool) -> r: Result<integer, bool> { if _ { Result::Ok(1) } else { Result::Err(_) } } where {
        examples { (true) -> Ok(1), (false) -> Ok(2) }
    }
}",
    );
    assert!(
        found.iter().any(|f| f.contains("A002") && f.contains("whatever its `_` give") && f.contains("never Ok(2)")),
        "{found:?}"
    );
    assert!(!found.iter().any(|f| f.contains("example 0")), "{found:?}");
}

// mitra: supports holes::rows_for_some
#[test]
fn a_given_the_partial_body_cannot_give_counts_against() {
    let found = findings(&WHO.replace(
        "given Identity::who(true, 1) -> Person { role: Role::Owner } when (true) then true",
        "given Identity::who(false, 1) -> Person { role: Role::Owner } when (false) then true",
    ));
    assert!(
        found.iter().any(|f| f.starts_with("finding[A027]") && f.contains("whatever its `_` give, it gives Person { role: Stranger }")),
        "{found:?}"
    );
}

// mitra: supports holes::same_inputs
#[test]
fn the_same_inputs_give_the_same_hole() {
    // Two calls at one input are one value: `who(r, 1) == who(r, 1)`.
    let found = findings(&WHO.replace(
        "claim stranger_shut: recognised || !o;",
        "claim stranger_shut: recognised || !o;\n        claim same: Identity::who(recognised, 1) == Identity::who(recognised, 1);",
    ));
    assert!(found.is_empty(), "{found:?}");
}

// mitra: supports holes::typed
#[test]
fn a_hole_whose_type_nothing_tells_is_refused() {
    let said = refused("subject S { record { } fn f(n: integer) -> b: bool { _ == _ } }");
    assert!(said.contains("P009") && said.contains("`_`"), "{said}");
}
