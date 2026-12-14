//! The quantifier (the user's A to G, 2026-11-30): `all x: T { p }` in a
//! claim, refuted at values drawn from the point; a contract that extends
//! another (M037); laws over two calls promised to stand-ins; a claim of
//! a part.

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

fn errors(text: &str) -> Vec<String> {
    let model = parse(text).unwrap_or_else(|e| panic!("{e}"));
    check(&model).iter().map(|e| e.to_string()).collect()
}

fn refused(text: &str) -> String {
    parse(text).map(|_| "parsed".to_string()).unwrap_or_else(|e| e.to_string())
}

const NAMES: &str = "subject S {
    record { }
    fn has(xs: [[~char]], n: [~char]) -> b: bool { xs.any { x -> x == n } }
    fn add(xs: [[~char]], y: [~char]) -> ys: [[~char]] { xs ++ [y] } where {
        claim kept: all n: [~char] { !has(xs, n) || has(ys, n) };
    }
}";

#[test]
fn a_broken_all_is_refuted_at_a_value_drawn_from_the_inputs() {
    let found = findings(&NAMES.replace("!has(xs, n) || has(ys, n)", "has(ys, n) == has(xs, n)"));
    assert!(found.iter().any(|f| f.contains("A001") && f.contains("claim `kept`")), "{found:?}");
    // Kept, it is not read through every text, and says so.
    let found = findings(NAMES);
    assert!(
        found.iter().any(|f| f.contains("claim `kept`: unknown") && f.contains("`all` over [~char] is not read through every value")),
        "{found:?}"
    );
}

#[test]
fn an_all_over_a_finite_type_is_read_whole() {
    let found = findings(
        "subject S { record { } claim swap: all a: bool, b: bool { (a && b) == (b && a) }; claim not: all a: bool { a }; }",
    );
    assert_eq!(found, ["finding[A001]: claim `not`: false where a = false\n --> S"], "{found:?}");
}

#[test]
fn a_claim_of_a_part_relates_two_functions() {
    let text = "subject S {
    record { }
    fn double(n: integer) -> m: integer { n + n }
    fn twice(n: integer) -> m: integer { 2 * n }
    claim same: all n: integer { double(n) == twice(n) };
    ensure alike: \"doubling and twice agree\" from (same);
}";
    assert!(findings(text).is_empty(), "{:?}", findings(text));
    let found = findings(&text.replace("double(n) == twice(n)", "double(n) == n"));
    assert!(found.iter().any(|f| f.contains("claim `same`: false where n = 1")), "{found:?}");
}

#[test]
fn a_name_an_all_binds_is_apart_from_an_input() {
    let found = findings(
        "subject S { record { } fn f(x: integer) -> y: integer { x } where { claim c: x == 0 || all x: integer { x != 0 }; } }",
    );
    assert!(found.iter().any(|f| f.contains("A001") && f.contains("claim `c`")), "{found:?}");
}

#[test]
fn all_is_written_only_in_a_claim() {
    let said = refused("subject S { record { } fn f(n: integer) -> b: bool { all k: integer { k == k } } }");
    assert!(said.contains("P025"), "{said}");
}

const READING: &str = "contract Standard {
    type Op;
    fn width(self, op: Self::Op) -> w: integer;
}
contract Reading: Standard {
    fn cost(self, op: Self::Op) -> c: integer;
    claim within(r: Self, o: Self::Op): Reading::cost(r, o) <= Standard::width(r, o);
}
subject Small {
    record { }
    impl Standard {
        type Op = integer;
        fn width(self, op: integer) -> w: integer { op + 1 }
    }
    impl Reading {
        fn cost(self, op: integer) -> c: integer { op }
    }
}
subject Core {
    fn width_of<S: Standard>(s: S, o: S::Op) -> w: integer { s.width(o) }
    fn cost_of<R: Reading>(r: R, o: R::Op) -> c: integer { r.cost(o) } where {
        claim bounded: c <= width_of(r, o);
    }
}";

#[test]
fn a_reading_is_a_standard_and_its_law_relates_the_two() {
    assert!(findings(READING).is_empty(), "{:?}", findings(READING));
}

#[test]
fn an_impl_says_the_contracts_it_extends() {
    let found = errors(&READING.replace("    impl Standard {\n        type Op = integer;\n        fn width(self, op: integer) -> w: integer { op + 1 }\n    }\n", "    fn width(self, op: integer) -> w: integer { op + 1 }\n").replace("    impl Reading {\n", "    impl Reading {\n        type Op = integer;\n"));
    assert!(
        found.iter().any(|e| e.contains("M037") && e.contains("`Reading` extends `Standard`")),
        "{found:?}"
    );
}

#[test]
fn a_law_over_two_calls_is_promised_to_a_stand_in() {
    let model = parse(
        "contract Monotone<T: Number> {
    fn f(x: T) -> y: T;
    claim rises(a: T, b: T): !(a <= b) || Monotone::f(a) <= Monotone::f(b);
}
subject P {
    record { }
    fn up(p: rational) -> q: rational { p + 1.0 }
    impl Monotone<rational> for up;
    fn both<F: Monotone<rational>>(f: F, a: rational) -> q: rational { f(a) }
}",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let stub = model.parts[0].functions.iter().find(|f| f.name == "both.f.Monotone").expect("the stand-in");
    let shown = mitra_lang::print::sim(&stub.claims[0].holds);
    assert!(shown.starts_with("all b: rational {"), "{shown}");
    assert!(shown.contains("P::both.f.Monotone(b)"), "{shown}");
}

/// Found rewriting the dogfood's promises (2026-11-30): a law may read
/// what a function of the contract it extends gives, an `Option` here,
/// by `match`.
#[test]
fn a_law_matches_on_what_a_super_contract_function_gives() {
    let text = "contract Standard {
    type Op;
    fn gives(self, op: Self::Op) -> t: Option<integer>;
}
contract Reading: Standard {
    fn cost(self, op: Self::Op) -> c: integer;
    claim small(r: Self, o: Self::Op): match Standard::gives(r, o) { Option::None => true, Option::Some(t) => Reading::cost(r, o) <= t };
}
subject Small {
    use Option from \"std\";
    record { }
    impl Standard {
        type Op = integer;
        fn gives(self, op: integer) -> t: Option<integer> { Some(op + 1) }
    }
    impl Reading {
        fn cost(self, op: integer) -> c: integer { op }
    }
}";
    assert!(errors(text).is_empty(), "{:?}", errors(text));
}

/// Found there too: the type an `all` names may be one of a parameter
/// (`R::Op`), and the names it binds tell a generic call's parameter.
#[test]
fn an_all_names_a_type_of_a_parameter_and_tells_a_call() {
    let text = "contract Reading {
    type Op;
    fn cost(self, op: Self::Op) -> c: integer;
}
subject Small {
    record { }
    impl Reading {
        type Op = integer;
        fn cost(self, op: integer) -> c: integer { op }
    }
}
subject Core {
    use Small;
    fn cost_of<R: Reading>(r: R, o: R::Op) -> c: integer { r.cost(o) }
    fn same<R: Reading>(r: R, o: R::Op) -> b: bool { true } where {
        claim each: all p: R::Op { cost_of(r, p) == cost_of(r, p) };
    }
    claim told: all s: Small, o: integer { cost_of(s, o) == o };
}";
    assert!(errors(text).is_empty(), "{:?}", errors(text));
    let found = findings(&text.replace("cost_of(s, o) == o", "cost_of(s, o) == o + 1"));
    assert!(found.iter().any(|f| f.contains("A001") && f.contains("claim `told`")), "{found:?}");
}
