//! Finding 46 E6 (the user's go, 2026-11-30): a value whose type holds
//! an opaque record is decided where nothing of that record is read, by
//! the case of a variant or the length of a sequence. Two values of an
//! opaque record stay never surely equal nor surely different.

use mitra_lang::agree::{agree, Settings};
use mitra_lang::check::check;
use mitra_lang::parse::parse;

/// The finding of each claim of `text`, or `held` when it holds.
fn verdicts(text: &str) -> Vec<String> {
    let m = parse(text).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(check(&m), vec![], "{text}");
    let (agreed, findings) = agree(&m, &Settings::default());
    let mut out: Vec<String> = findings
        .iter()
        .map(|f| f.to_string())
        .filter(|f| !f.contains("A021"))
        .collect();
    // The claims that hold: not the other comparisons (a claim against
    // another, A004).
    let held = agreed
        .iter()
        .filter(|a| a.against.starts_with("claim") && matches!(a.agreement, mitra_lang::agree::Agreement::Holds))
        .count();
    out.push(format!("{held} held"));
    out
}

const HEAD: &str = "environment record T;\nsubject s {\n";

// mitra: supports agree::opaque_read
#[test]
fn a_case_or_a_length_is_read_without_the_record() {
    // `None == None`, whatever `T` is.
    let none = format!("{HEAD}    fn none(_g: [T]) -> t: Option<T> {{ Option::None }} where {{\n        claim is_none: t == Option::None;\n    }}\n}}");
    assert_eq!(verdicts(&none), ["1 held"]);
    // An empty sequence and the others read apart.
    let first = format!("{HEAD}    fn first(g: [T]) -> t: Option<T> {{ if g.len() == 0 {{ Option::None }} else {{ Option::Some(g[0]) }} }} where {{\n        claim empty: g.len() != 0 || t == Option::None;\n    }}\n}}");
    assert_eq!(verdicts(&first), ["1 held"]);
    // A fold over an empty sequence gives what it starts from.
    let fold = format!("{HEAD}    fn last(g: [T]) -> t: Option<T> {{ g.fold(t: Option::None) {{ x -> Option::Some(x) }} }} where {{\n        claim empty: g.len() != 0 || t == Option::None;\n    }}\n}}");
    assert_eq!(verdicts(&fold), ["1 held"]);
}

// mitra: supports agree::opaque_read
#[test]
fn two_opaque_values_are_never_surely_equal() {
    // Equal: unknown, never held.
    let same = format!("{HEAD}    fn pick(a: T, b: T) -> t: T {{ a }} where {{\n        claim same: a == b;\n    }}\n}}");
    let found = verdicts(&same);
    assert!(found[0].starts_with("finding[A007]: claim `same`"), "{found:?}");
    assert_eq!(found.last().unwrap(), "0 held");
    // Different: unknown too.
    let other = same.replace("claim same: a == b;", "claim other: a != b;");
    assert!(verdicts(&other)[0].starts_with("finding[A007]: claim `other`"));
    // A case that is not the one given: refused or unknown, never held.
    let wrong = format!("{HEAD}    fn first(g: [T]) -> t: Option<T> {{ if g.len() == 0 {{ Option::None }} else {{ Option::Some(g[0]) }} }} where {{\n        claim never: t == Option::None;\n    }}\n}}");
    let found = verdicts(&wrong);
    assert_eq!(found.last().unwrap(), "0 held", "{found:?}");
}

/// A variant or a record made of an opaque record is known as any other:
/// which case it is, and its other fields (found by the evals of
/// `agree::opaque_read`, 2026-12-22: `R::Good(t)` was not decided).
// mitra: supports agree::opaque_read
#[test]
fn a_case_made_of_an_opaque_record_is_known() {
    let case = "environment record T;\nsubject enum R { Good(T), Bad }\nsubject record P { t: T, n: integer }\nsubject s {\n    fn good(t: T) -> n: integer { match R::Good(t) { Good(_) => 1, Bad => 2 } } where { claim first: n == 1; }\n    fn made(t: T) -> r: R { R::Good(t) } where { claim is_good: match r { Good(_) => true, Bad => false }; }\n    fn field(t: T) -> n: integer { P { t: t, n: 3 }.n } where { claim three: n == 3; }\n}";
    assert_eq!(verdicts(case).last().unwrap(), "3 held");
    // The other case never holds.
    let wrong = case.replace("n == 1;", "n == 2;").replace("Good(_) => true, Bad => false", "Good(_) => false, Bad => true").replace("n == 3;", "n == 4;");
    assert_eq!(verdicts(&wrong).last().unwrap(), "0 held");
}

/// Claims over an opaque record fit together when values known by their
/// name, `#a` and `#b`, keep them all: `none of 0 points` was a false
/// alarm (the user's go, 2026-12-22). A claim itself is never decided
/// at such values: that two names are two values would refute `u == t`.
// mitra: supports agree::opaque_read
#[test]
fn claims_over_an_opaque_record_fit_together() {
    let kept = format!("{HEAD}    fn same(t: T) -> u: T where {{\n        claim kept: u == t;\n    }}\n}}");
    assert_eq!(verdicts(&kept), ["0 held"]);
    let other = kept.replace("u == t", "u != t");
    assert_eq!(verdicts(&other), ["0 held"]);
    let clash = kept.replace("claim kept: u == t;", "claim kept: u == t;\n        claim other: u != t;");
    let said = verdicts(&clash);
    assert!(said.iter().any(|f| f.contains("its claims together: unknown")), "{said:?}");
    let eq = format!("{HEAD}    fn eq(t: T, u: T) -> o: bool {{ t == u }} where {{\n        claim always: t == u;\n    }}\n}}");
    let said = verdicts(&eq);
    assert!(said.iter().any(|f| f.contains("claim `always`: unknown")), "{said:?}");
}
