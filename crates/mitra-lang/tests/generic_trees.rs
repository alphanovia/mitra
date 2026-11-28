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
