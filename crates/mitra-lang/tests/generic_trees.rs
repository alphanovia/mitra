//! A tree with a type parameter, `Expression<Op>`: its inner trees are
//! told by the outer one, in an example and in a body, through a tuple
//! too (found modelling `src/expression.rs`, 2026-11-28).

use mitra_lang::agree::{agree, Settings};
use mitra_lang::check::check;
use mitra_lang::parse::parse;

const TREE: &str = "subject enum T<Op> { Name([~char]), One(Op, T<Op>), Two(Op, T<Op>, T<Op>) }\n";

fn holds(text: &str) {
    let m = parse(text).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    assert_eq!(check(&m), vec![], "{text}");
    let found: Vec<String> = agree(&m, &Settings::default()).1.iter().map(|f| f.to_string()).collect();
    assert_eq!(found, Vec::<String>::new(), "{text}");
}

#[test]
fn an_inner_tree_of_an_example_is_told_by_the_outer() {
    holds(&format!(
        "{TREE}subject s {{
    fn names(e: T<integer>) -> n: integer {{
        match e {{ Name(_x) => 1, One(_o, a) => names(a), Two(_o, a, b) => names(a) + names(b) }}
    }} where {{
        examples {{ (T::Two(0, T::Name(\"x\"), T::One(1, T::Name(\"y\")))) -> 2, (T::Name(\"x\")) -> 1 }}
    }}
}}"
    ));
}

#[test]
fn a_tree_in_a_tuple_is_told_by_where_it_goes() {
    holds(&format!(
        "{TREE}subject s {{
    fn count(ps: [([~char], T<integer>)]) -> n: integer {{ ps.len() }}
    fn one(x: [~char]) -> n: integer {{ count([(x, T::Name(x))]) }} where {{
        examples {{ (\"a\") -> 1 }}
    }}
    fn wrap(x: [~char]) -> t: T<integer> {{ T::One(0, T::Name(x)) }} where {{
        examples {{ (\"a\") -> T::One(0, T::Name(\"a\")) }}
    }}
}}"
    ));
}

// Found rewriting `src/expression.mitra` in the code's shape, with
// contracts (2026-11-30).

const ROSE: &str = "subject enum E<Op> { Name([~char]), Apply(Op, [A<Op>]) }
subject record A<Op> { binds: [[~char]], body: E<Op> }
";

#[test]
fn a_record_inside_a_tree_inside_the_record_is_told() {
    holds(&format!(
        "{ROSE}subject s {{
    fn size<Op>(e: E<Op>) -> n: integer {{
        match e {{ Name(_x) => 1, Apply(_o, args) => args.fold(n: 1) {{ a -> n + size(a.body) }} }}
    }} where {{
        examples {{
            (E::Apply(0, [A {{ binds: [], body: E::Apply(1, [A {{ binds: [\"x\"], body: E::Name(\"x\") }}]) }}])) -> 3
        }}
    }}
    fn same(e: E<integer>) -> f: E<integer> {{ e }} where {{
        examples {{
            (E::Apply(0, [A {{ binds: [\"y\"], body: E::Apply(1, [A {{ binds: [], body: E::Name(\"y\") }}]) }}]))
                -> E::Apply(0, [A {{ binds: [\"y\"], body: E::Apply(1, [A {{ binds: [], body: E::Name(\"y\") }}]) }}])
        }}
    }}
}}"
    ));
}

#[test]
fn a_fold_from_some_empty_is_told_by_its_turn() {
    holds(
        "subject s {
    fn kept(xs: [integer]) -> r: integer {
        match xs.fold(ts: Option::Some([])) { x ->
            match ts {
                None => Option::None,
                Some(before) => if x < 0 { Option::None } else { Option::Some(before ++ [x]) }
            }
        } {
            None => 0,
            Some(ys) => ys.len()
        }
    } where {
        examples { ([1, 2]) -> 2, ([1, -1]) -> 0 }
    }
}",
    );
}

#[test]
fn a_contract_names_std_types_of_its_own_types() {
    holds(
        "subject enum Fault<F> { Op(F), Stuck }
contract Reading {
    type Value;
    type Failure;
    fn apply(self, args: [Result<Self::Value, Fault<Self::Failure>>]) -> r: Result<Self::Value, Fault<Self::Failure>>;
}
subject s {
    fn first<R: Reading>(r: R, xs: [Result<R::Value, Fault<R::Failure>>]) -> o: [Result<R::Value, Fault<R::Failure>>] {
        xs.fold(out: []) { x -> out ++ [r.apply([x])] }
    }
}",
    );
}

// Finding 46 E28 (2026-12-21): a type parameter named like a model's
// enum, `Op` and `enum Op`, made the function at the enum be the one
// checked at the parameter's stand-in, whose three values hold no fourth
// variant: no value at `Op::S`.

#[test]
fn a_parameter_named_like_an_enum_is_not_its_stand_in() {
    holds(
        "subject enum E<Op> { N([~char]), Ap(Op, [E<Op>]) }
subject enum Op { P, Q, R, S }
subject s {
    fn same<Op>(e: E<Op>) -> r: E<Op> {
        match e { N(_n) => e, Ap(o, args) => E::Ap(o, args) }
    }
    fn at(e: E<Op>) -> r: E<Op> { same(e) } where {
        examples { (E::Ap(Op::S, [])) -> E::Ap(Op::S, []), (E::Ap(Op::P, [])) -> E::Ap(Op::P, []) }
    }
}",
    );
}
