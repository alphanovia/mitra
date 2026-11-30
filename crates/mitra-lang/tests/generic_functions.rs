//! Type parameters on functions (the user's topic 1, 2026-11-30):
//! `fn first<T>(…)`, read at each call by what it is given or where it
//! goes, or written `f::<T>(…)`; checked once at stand-in types; each
//! call and row at other types a function of its own.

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

const LISTS: &str = "subject Lists {
    fn first<T>(xs: [T], d: T) -> o: T { if xs.len() == 0 { d } else { xs[0] } } where {
        examples { ([7, 8], 0) -> 7, ([], true) -> true }
    }
    fn empty<T>() -> xs: [T] { [] }
    fn start(n: integer) -> m: integer { first(empty::<integer>(), n) } where {
        examples { (2) -> 2 }
    }
}";

#[test]
fn a_call_and_a_row_at_a_type_are_a_function_of_their_own() {
    let fs = functions(LISTS);
    for f in ["Lists::first", "Lists::first<integer>", "Lists::first<bool>", "Lists::empty<integer>"] {
        assert!(fs.contains(&f.to_string()), "{f} in {fs:?}");
    }
    assert!(findings(LISTS).is_empty());
}

#[test]
fn a_body_is_checked_at_stand_in_types() {
    // `c == b` fails at the stand-in: `a₁` and `a₂` differ.
    let found = findings(
        "subject S { fn pick<A>(a: A, b: A) -> c: A { a } where { claim second: c == b; } }",
    );
    assert!(found.iter().any(|f| f.contains("A001") && f.contains("a = a₁, b = a₂")), "{found:?}");
    let held = findings(
        "subject S { fn pick<A>(a: A, b: A, l: bool) -> c: A { if l { a } else { b } } where { claim from: c == a || c == b; } }",
    );
    assert!(held.is_empty(), "{held:?}");
}

#[test]
fn a_type_nothing_tells_is_refused_where_it_is_called() {
    let e = refused("subject S { fn empty<T>() -> xs: [T] { [] } fn n() -> k: integer { empty().len() } }");
    assert!(e.contains("P009") && e.contains("`T` of `empty`") && e.contains("empty::<integer>"), "{e}");
}

#[test]
fn a_turbofish_gives_as_many_types_as_the_function_has() {
    let e = refused("subject S { fn empty<T>() -> xs: [T] { [] } fn n() -> k: integer { empty::<integer, bool>().len() } }");
    assert!(e.contains("P019") && e.contains("1 type parameter"), "{e}");
}

#[test]
fn a_bound_refuses_a_type_at_the_call() {
    let e = refused("subject S { fn double<T: Number>(x: T) -> y: T { x + x } fn b(v: bool) -> w: bool { double(v) } }");
    assert!(e.contains("P020") && e.contains("`T` is `bool`"), "{e}");
    // A number bound is checked at integer, and its claims at rational too.
    let fs = functions("subject S { fn double<T: Number>(x: T) -> y: T { x + x } where { claim c: y == x + x; } }");
    assert_eq!(fs, ["S::double", "S::double<rational>"]);
}

#[test]
fn a_generic_function_calls_another_at_its_own_parameter() {
    let text = "subject enum Tree<Op> { Leaf(Op), Two(Op, Tree<Op>, Tree<Op>) }
    subject S {
        fn size<Op>(t: Tree<Op>) -> n: integer {
            match t { Leaf(_o) => 1, Two(_o, a, b) => size(a) + size(b) + 1 }
        } where { examples { (Tree::Two(0, Tree::Leaf(1), Tree::Leaf(2))) -> 3 } }
        fn top(t: Tree<bool>) -> n: integer { size(t) }
    }";
    let fs = functions(text);
    assert!(fs.contains(&"S::size<integer>".to_string()) && fs.contains(&"S::size<bool>".to_string()), "{fs:?}");
    assert!(findings(text).is_empty());
}

#[test]
fn a_call_on_an_element_of_a_list_taken_apart_ends() {
    let rose = "subject enum Rose<Op> { Name([~char]), Apply(Op, [Rose<Op>]) }
    subject S {
        fn size<Op>(e: Rose<Op>) -> n: integer {
            match e { Name(_x) => 1, Apply(_o, args) => args.fold(n: 1) { a -> n + size(a) } }
        } where { examples { (Rose::Apply(0, [Rose::Name(\"x\"), Rose::Apply(1, [])])) -> 3 } }
        fn head<Op>(e: Rose<Op>) -> n: integer {
            match e { Name(_x) => 0, Apply(_o, args) => if args.len() == 0 { 0 } else { head(args[0]) + 1 } }
        }
    }";
    assert!(findings(rose).is_empty(), "{:?}", findings(rose));
    // Through a field of an element too: Rust's `Arg { binds, body }`.
    let args = "subject record Arg<Op> { binds: [[~char]], body: Expr<Op> }
    subject enum Expr<Op> { Name([~char]), Apply(Op, [Arg<Op>]) }
    subject S {
        fn size<Op>(e: Expr<Op>) -> n: integer {
            match e { Name(_x) => 1, Apply(_o, args) => args.fold(n: 1) { a -> n + size(a.body) } }
        } where { examples { (Expr::Apply(0, [Arg { binds: [], body: Expr::Name(\"x\") }])) -> 2 } }
    }";
    assert!(findings(args).is_empty(), "{:?}", findings(args));
    let bad = "subject enum Rose<Op> { Name([~char]), Apply(Op, [Rose<Op>]) }
    subject S {
        fn bad<Op>(e: Rose<Op>) -> n: integer {
            match e { Name(_x) => 1, Apply(o, args) => bad(Rose::Apply(o, args)) }
        }
    }";
    let errors: Vec<String> = check(&parse(bad).unwrap()).iter().map(|e| e.to_string()).collect();
    assert!(errors.iter().any(|e| e.contains("M019")), "{errors:?}");
}
