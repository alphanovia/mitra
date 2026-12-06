//! Distinct opaque values (the user's A to D, 2026-12-04; finding 45
//! J7): `#a` in an example or a row is one value known only by its
//! name. The same name is the same value, two names two values; only of
//! a type whose values are not all written (M038).

use mitra_lang::agree::{agree, Settings};
use mitra_lang::check::check;
use mitra_lang::parse::parse;

/// Its errors, else its findings and the count of comparisons that hold.
fn said(text: &str) -> Vec<String> {
    let m = parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    let errors: Vec<String> = check(&m).iter().map(|e| e.to_string()).collect();
    if !errors.is_empty() {
        return errors;
    }
    let (agreed, findings) = agree(&m, &Settings::default());
    let mut out: Vec<String> = findings
        .iter()
        .map(|f| f.to_string())
        .filter(|f| !f.contains("A021"))
        .collect();
    let held = agreed
        .iter()
        .filter(|a| matches!(a.agreement, mitra_lang::agree::Agreement::Holds))
        .count();
    out.push(format!("{held} of {} hold", agreed.len()));
    out
}

const CODER: &str = "subject record Tree { .. }
environment Coder {
    fn code() -> t: Tree;
    fn fix(t: Tree) -> u: Tree;
    fn score(t: Tree) -> n: integer;
}
";

// mitra: supports simulation::named_values
#[test]
fn a_given_answers_the_named_value_it_is_written_at() {
    let run = format!("{CODER}subject Factory {{
    fn run() -> n: integer {{ Coder::score(Coder::fix(Coder::code())) }} where {{
        examples {{
            given Coder::code() -> #before, Coder::fix(#before) -> #after,
                  Coder::score(#before) -> 1, Coder::score(#after) -> 3
            when () then 3
        }}
    }}
}}");
    let found = said(&run);
    // `score(#before)` is given and never called: the run scores the fixed tree.
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].starts_with("finding[A015]: example 0: `Coder::score(#before)` is given but never called"), "{found:?}");
    // A fix that gives the same tree back: `score(#after)` is never asked.
    let same = run.replace("Coder::fix(#before) -> #after", "Coder::fix(#before) -> #before");
    let found = said(&same);
    assert!(found[0].starts_with("finding[A002]: example 0: the body gives 1 at ()"), "{found:?}");
    assert!(found[1].starts_with("finding[A015]: example 0: `Coder::score(#after)` is given but never called"), "{found:?}");
}

// mitra: supports simulation::named_values
#[test]
fn one_name_is_one_value_and_two_names_two() {
    let same = format!("{CODER}subject s {{
    fn same(a: Tree, b: Tree) -> s: bool {{ a == b }} where {{
        examples {{ (#a, #a) -> true, (#a, #b) -> false, (Tree::#c, #d) -> false }}
    }}
    fn keep(a: Tree, _b: Tree) -> t: Tree {{ a }} where {{
        examples {{ (#a, #b) -> #a }}
    }}
}}");
    assert_eq!(said(&same), ["4 of 4 hold"]);
    let wrong = same.replace("(#a, #b) -> #a", "(#a, #b) -> #b");
    let found = said(&wrong);
    assert!(found[0].starts_with("finding[A002]: example 0: the body gives #a"), "{found:?}");
}

// mitra: supports simulation::named_values
#[test]
fn a_named_value_of_a_type_parameter_or_an_opaque_record() {
    let text = "environment record Secret;
subject s {
    fn first<T>(xs: [T]) -> o: Option<T> { if xs.len() == 0 { None } else { Some(xs[0]) } } where {
        examples { ([#a, #b]) -> Some(#a), ([]) -> None, ([T::#c]) -> Some(#c) }
    }
    fn keep(s: Secret) -> k: Secret { s } where { examples { (#s) -> #s } }
}";
    let found = said(text);
    assert_eq!(found.len(), 1, "{found:?}");
    let (held, all) = found[0].split_once(" of ").unwrap();
    assert_eq!(format!("{held} hold"), all, "{found:?}");
}

#[test]
fn a_name_of_a_type_whose_values_are_written_is_m038() {
    let text = "subject record Tree { .. }
subject record Point { x: integer }
environment record Model;
subject s {
    fn twice(n: integer) -> m: integer { n + n } where { examples { (#a) -> #a } }
    fn x(p: Point) -> m: integer { p.x } where { examples { (#p) -> 1 } }
    fn pick(a: Tree, _m: Model) -> t: Tree { a } where { examples { (#a, #a) -> #a } }
}";
    assert_eq!(
        said(text),
        [
            "error[M038]: example 0: `#a` is a `Tree` and a `Model`: one name is one value, of one type\n --> s::pick",
            "error[M038]: example 0: `#a` is a value of `integer`, whose values are written: write the value itself; a name is only for a record with `..`, an opaque record or a type parameter\n --> s::twice",
            "error[M038]: example 0: `#p` is a value of `Point`, whose values are written: write the value itself; a name is only for a record with `..`, an opaque record or a type parameter\n --> s::x",
        ]
    );
}

#[test]
fn a_named_value_is_not_written_in_a_body() {
    let text = "subject record Tree { .. }
subject s { fn body(a: Tree) -> b: bool { a == #x } }";
    let e = parse(text).unwrap_err();
    assert!(e.to_string().contains("a named value, `#a`, is written only in an example or a row"), "{e}");
}
