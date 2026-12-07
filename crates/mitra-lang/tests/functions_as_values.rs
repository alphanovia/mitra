//! Functions as values (the user's A to F, 2026-11-30): an input of type
//! `fn(T) -> U`, or `F` bounded by a contract plain functions fulfil;
//! only named functions are values, never compared; checked once with
//! the input opaque, and each call at a named function a function of its
//! own; a row names the function by its path.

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

fn functions(text: &str) -> Vec<String> {
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    model
        .parts
        .iter()
        .flat_map(|p| p.functions.iter().map(move |f| format!("{}::{}", p.name, f.name)))
        .collect()
}

const PRICES: &str = "subject Prices {
    record { }
    fn with_tax(p: rational) -> q: rational { p * 1.2 }
    fn halve(p: rational) -> q: rational { p / 2.0 }
    fn twice(f: fn(rational) -> rational, p: rational) -> q: rational { f(f(p)) } where {
        examples { (Prices::with_tax, 2.0) -> 2.88 }
    }
    fn four(f: fn(rational) -> rational, p: rational) -> q: rational { twice(f, twice(f, p)) }
    fn sixteenth(p: rational) -> q: rational { four(halve, p) } where {
        examples { (16.0) -> 1.0 }
    }
}";

// mitra: supports higher::made_at_functions
#[test]
fn each_call_at_a_named_function_is_a_function_of_its_own() {
    let fs = functions(PRICES);
    for f in [
        "Prices::twice",
        "Prices::twice<Prices.with_tax>",
        "Prices::twice<Prices.halve>",
        "Prices::four",
        "Prices::four<Prices.halve>",
        "Prices::twice.f.fn",
    ] {
        assert!(fs.contains(&f.to_string()), "{f} in {fs:?}");
    }
    assert!(findings(PRICES).is_empty(), "{:?}", findings(PRICES));
}

// mitra: supports higher::made_at_functions
#[test]
fn a_row_runs_the_function_it_names() {
    let wrong = PRICES.replace("(Prices::with_tax, 2.0) -> 2.88", "(Prices::halve, 2.0) -> 0.6");
    let found = findings(&wrong);
    assert!(
        found.iter().any(|f| f.contains("A002") && f.contains("twice<Prices.halve>") && f.contains("0.5")),
        "{found:?}"
    );
}

const POSITIVE: &str = "contract Positive {
    fn f(x: integer) -> y: integer;
    claim above(x: integer): Positive::f(x) >= 1;
}
subject Prices {
    record { }
    fn fee(n: integer) -> c: integer { if n > 1 { n } else { 1 } }
    impl Positive for fee;
    fn plain(n: integer) -> c: integer { n }
    fn charged<F: Positive>(f: F, n: integer) -> c: integer { f(n) + 1 } where {
        claim paid: c >= 2;
        examples { (Prices::fee, 3) -> 4 }
    }
}";

// mitra: supports higher::checked_opaque
#[test]
fn a_bounded_function_is_known_by_its_contracts_claims() {
    assert!(findings(POSITIVE).is_empty(), "{:?}", findings(POSITIVE));
    // Without the bound, `f` is any function, and `paid` is not decided.
    let any = POSITIVE.replace("fn charged<F: Positive>(f: F,", "fn charged(f: fn(integer) -> integer,");
    let found = findings(&any);
    assert!(found.iter().any(|f| f.contains("claim `paid`")), "{found:?}");
}

#[test]
fn a_bound_takes_only_a_function_that_fulfils_it() {
    let wrong = POSITIVE.replace(
        "examples { (Prices::fee, 3) -> 4 }",
        "examples { (Prices::fee, 3) -> 4 }\n    }\n    fn other(n: integer) -> c: integer { charged(plain, n) } where {",
    );
    let said = refused(&wrong);
    assert!(
        said.contains("P020") && said.contains("`plain` has no `impl Positive for plain`"),
        "{said}"
    );
}

// mitra: supports higher::only_called
#[test]
fn functions_are_never_compared() {
    let said = refused(
        "subject S { record { } fn same(f: fn(integer) -> integer, g: fn(integer) -> integer) -> b: bool { f == g } }",
    );
    assert!(said.contains("P022"), "{said}");
}

// mitra: supports higher::only_called
#[test]
fn a_function_is_only_called_or_passed_on() {
    let held = refused(
        "subject S { record { } fn h(p: integer) -> q: integer { p } fn keep(a: integer) -> q: integer { let g = h; a } }",
    );
    assert!(held.contains("P023"), "{held}");
    let given = refused(
        "subject S { record { } fn h(p: integer) -> q: integer { p } fn keep(a: integer) -> q: integer { h(h) } }",
    );
    assert!(given.contains("P023"), "{given}");
    let typed = refused("subject S { record { } fn pick(a: integer) -> f: fn(integer) -> integer { a } }");
    assert!(typed.contains("P023"), "{typed}");
}

// mitra: supports higher::only_called
#[test]
fn only_a_function_input_is_called() {
    let said = refused("subject S { record { } fn call(a: integer) -> q: integer { a(1) } }");
    assert!(said.contains("P024") && said.contains("`a` is `integer`"), "{said}");
}

const COUNT: &str = "contract Pred<T> {
    fn holds(x: T) -> b: bool;
}
subject S {
    record { }
    fn is_pos(x: integer) -> b: bool { x > 0 }
    fn id(x: bool) -> b: bool { x }
    impl Pred<integer> for is_pos;
    fn count<T>(xs: [T], p: fn(T) -> bool) -> n: integer {
        xs.fold(n: 0) { x -> if p(x) { n + 1 } else { n } }
    } where {
        examples { ([1, -2, 3], S::is_pos) -> 2, ([true, false], S::id) -> 1, ([], S::is_pos) -> 0 }
    }
    fn every<T>(xs: [T], p: fn(T) -> bool) -> b: bool { count(xs, p) == xs.len() }
    fn kept<T, F: Pred<T>>(xs: [T], f: F) -> n: integer { count(xs, f) } where {
        examples { ([1, -2, 3], S::is_pos) -> 2 }
    }
    fn positive(xs: [integer]) -> b: bool { every(xs, is_pos) } where {
        examples { ([1, 2]) -> true, ([1, -2]) -> false }
    }
}";

// mitra: supports higher::generic_inputs
#[test]
fn a_generic_function_takes_a_function_over_its_type_parameter() {
    let fs = functions(COUNT);
    for f in [
        "S::count",
        "S::count.p.fn",
        "S::count<integer>",
        "S::count<integer><S.is_pos>",
        "S::count<bool><S.id>",
        "S::every<integer><S.is_pos>",
        "S::kept<integer>.f.Pred",
    ] {
        assert!(fs.contains(&f.to_string()), "{f} in {fs:?}");
    }
    assert!(findings(COUNT).is_empty(), "{:?}", findings(COUNT));
}

// mitra: supports higher::generic_inputs
#[test]
fn a_row_of_a_generic_function_runs_the_function_it_names_at_its_types() {
    let wrong = COUNT.replace("([1, -2, 3], S::is_pos) -> 2, ", "([1, -2, 3], S::is_pos) -> 3, ");
    let found = findings(&wrong);
    assert!(
        found.iter().any(|f| f.contains("A002") && f.contains("count<integer><S.is_pos>") && f.contains("gives 2")),
        "{found:?}"
    );
}

// mitra: supports higher::generic_inputs
#[test]
fn a_bound_may_name_an_earlier_type_parameter() {
    let bad = COUNT.replace(
        "fn positive(xs: [integer])",
        "fn wrong(xs: [integer]) -> n: integer { kept(xs, id) }\n    fn positive(xs: [integer])",
    );
    let e = refused(&bad);
    assert!(e.contains("P020") && e.contains("Pred<integer>") && e.contains("`id`"), "{e}");
}

#[test]
fn a_function_inputs_type_nothing_declares_names_the_input() {
    let model = parse("subject S { record { } fn a(p: fn(Foo) -> bool) -> b: bool { true } }").unwrap();
    let errors: Vec<String> = check(&model).iter().map(|e| e.to_string()).collect();
    assert!(
        errors.iter().any(|e| e.contains("M003") && e.contains("the function input `p` of `a`")),
        "{errors:?}"
    );
}
