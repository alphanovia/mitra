//! Empty sets (finding 17, C9). A rule's set whose range holds no point,
//! `1..0` or `3..3`, is an error of check (M034). One whose condition
//! leaves no point is known only once its points are listed: explain
//! says so (X013) and gives the all, or the any, nothing from its
//! points: never `explained` from no evidence.

use mitra_lang::check::check;
use mitra_lang::evidence::Ledger;
use mitra_lang::explain::{explain, Settings, Verdict};
use mitra_lang::judgement::Prop;
use mitra_lang::parse::parse;
use proptest::prelude::*;

/// A model of one rule: `f::c |- all x in (a: lo..hi) where cond`.
fn model(quantifier: &str, lo: i64, hi: i64, cond: &str) -> String {
    let such = match cond {
        "" => String::new(),
        c => format!(" where {c}"),
    };
    format!(
        "subject s {{\n    fn f(a: integer) -> b: integer {{ a }} where {{\n        claim c: b == a;\n        rule r: f::c |- {quantifier} x in (a: {lo}..{hi}){such}: correct(f, x);\n    }}\n}}"
    )
}

fn codes(text: &str) -> (Vec<String>, Vec<String>, bool) {
    let m = parse(text).unwrap();
    let errors: Vec<String> = check(&m).iter().map(|e| e.code.to_string()).collect();
    if !errors.is_empty() {
        return (errors, vec![], false);
    }
    let e = explain(&m, &Ledger::default(), &Settings::default());
    let findings = e.findings.iter().map(|f| f.code.to_string()).collect();
    let explained = e.verdicts.iter().any(|v| {
        matches!(v.prop, Prop::All { .. } | Prop::Any { .. }) && v.verdict == Verdict::Explained
    });
    (vec![], findings, explained)
}

#[test]
fn a_backwards_range_is_an_error() {
    assert_eq!(codes(&model("all", 1, 0, "")).0, ["M034"]);
    assert_eq!(codes(&model("any", 5, 5, "")).0, ["M034"]);
    assert_eq!(codes(&model("all", 0, 1, "")).0, Vec::<String>::new());
}

#[test]
fn a_condition_no_point_meets_is_a_finding() {
    let (errors, findings, explained) = codes(&model("all", 0, 3, "a > 5"));
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(findings, ["X013"]);
    assert!(!explained);
    let (_, findings, explained) = codes(&model("any", 0, 3, "a > 5"));
    assert_eq!(findings, ["X013"]);
    assert!(!explained);
}

/// The model alone says the all: with no evidence it is unsupported, and
/// no X013 where a point is in the set.
#[test]
fn a_set_with_points_is_left_as_it_was() {
    let (errors, findings, explained) = codes(&model("all", 0, 3, "a > 1"));
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(findings, Vec::<String>::new());
    assert!(!explained);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]
    /// M034 exactly when the range holds no point; else X013 exactly
    /// when the condition leaves none; and with no evidence an all or an
    /// any is never explained.
    #[test]
    fn empty_is_said_once_and_never_explained(
        all in any::<bool>(),
        lo in -4i64..6,
        hi in -4i64..6,
        bar in -6i64..8,
        cond in 0usize..3,
    ) {
        let (text, holds) = match cond {
            0 => (String::new(), (lo..hi).count()),
            1 => (format!("a > {bar}"), (lo..hi).filter(|a| *a > bar).count()),
            _ => (format!("a < {bar}"), (lo..hi).filter(|a| *a < bar).count()),
        };
        let quantifier = if all { "all" } else { "any" };
        let (errors, findings, explained) = codes(&model(quantifier, lo, hi, &text));
        if lo >= hi {
            prop_assert_eq!(errors, vec!["M034".to_string()]);
        } else {
            prop_assert!(errors.is_empty());
            let want: Vec<String> = match holds {
                0 => vec!["X013".to_string()],
                _ => vec![],
            };
            prop_assert_eq!(findings, want);
        }
        prop_assert!(!explained);
    }
}

/// The claims of `meant` in src/check.mitra, at every range of small ends:
/// one that holds no point is M034, and the range it says was likely meant
/// holds one.
#[test]
fn an_empty_range_says_one_that_holds_a_point() {
    for low in -3..=3i64 {
        for high in -3..=3i64 {
            let text = format!("subject a {{ fn f(x: integer) -> y: integer where {{ claim c: y == x; rule r: f::c |- all p in (x: {low}..{high}): correct(f, p); }} }}");
            let errors = mitra_lang::check::check(&mitra_lang::parse::parse(&text).unwrap());
            // meant::kept
            assert_eq!(errors.is_empty(), low < high, "{text}: {errors:?}");
            let Some(e) = errors.first() else { continue };
            assert_eq!((errors.len(), e.code.to_string().as_str()), (1, "M034"), "{errors:?}");
            let meant = e.message.split_once("did you mean `x: ").unwrap().1.split('`').next().unwrap();
            let (l, h) = meant.split_once("..").unwrap();
            let (l, h): (i64, i64) = (l.parse().unwrap(), h.parse().unwrap());
            // meant::holds_a_point, meant::starts_low
            assert!(l < h && l <= low && l <= high, "{}", e.message);
            assert_eq!((l, h), if low == high { (low, low + 1) } else { (high, low) }, "{}", e.message);
        }
    }
}

/// The claims of `holds` in src/check.mitra, at every range of small ends
/// and every row in it or out: of what a function takes, and gives.
#[test]
fn a_row_is_in_its_range_or_refused() {
    for low in 0..=4i64 {
        for high in 0..=4i64 {
            for n in -1..=5i64 {
                for (takes, gives, fact) in [(format!("{low}..={high}"), "integer".to_string(), format!("({n}) -> 0")), ("integer".to_string(), format!("{low}..={high}"), format!("(0) -> {n}"))] {
                    let text = format!("subject a {{ fn f(x: {takes}) -> y: {gives} where {{ fact {fact}; }} }}");
                    let codes: Vec<String> = mitra_lang::check::check(&mitra_lang::parse::parse(&text).unwrap()).iter().map(|e| e.code.to_string()).collect();
                    let held = !codes.contains(&"M026".to_string());
                    // holds::ends, holds::outside, holds::backwards
                    assert!(low > high || n != low && n != high || held, "{text}: {codes:?}");
                    assert!(!(n < low || high < n) || !held, "{text}: {codes:?}");
                    assert!(low <= high || !held, "{text}: {codes:?}");
                    // And a range that holds no number is said for itself.
                    assert_eq!(codes.contains(&"M025".to_string()), low > high, "{text}: {codes:?}");
                }
            }
        }
    }
}

/// The claims of `from_points` in src/explain.mitra, of an all and of an
/// any over three points, each in the set or not, and the function
/// measured right there or wrong.
#[test]
fn a_set_gives_only_what_its_points_give() {
    let mut met = std::collections::BTreeSet::new();
    for quantifier in ["all", "any"] {
        for cut in 0..=3i64 {
            for bits in 0..8u32 {
                let right = |a: i64| bits >> a & 1 == 1;
                let text = format!("subject s {{ fn f(a: integer) -> b: integer {{ a }} where {{ claim c: b == a; rule r: |- {quantifier} x in (a: 0..3) where a >= {cut}: correct(f, x); }} }}");
                let m = parse(&text).unwrap();
                assert_eq!(check(&m), vec![], "{text}");
                let m = mitra_lang::store::tied(&m, "tie s::f at \"src/lib.rs/f\";").unwrap().0;
                let runs: Vec<String> = (0..3).map(|a| format!("measure s::f ({a}) -> {} by \"test:t\";", if right(a) { a } else { a + 7 })).collect();
                let (ledger, refused) = mitra_lang::store::read_store("s", &runs.join(" "), &m, &m.ties).unwrap();
                assert!(refused.is_empty(), "{refused:?}");
                let e = explain(&m, &ledger, &Settings::default());
                let v = e.verdicts.iter().find(|v| matches!(v.prop, Prop::All { .. } | Prop::Any { .. })).unwrap();
                let said = match &v.verdict {
                    Verdict::Explained | Verdict::Assumed { .. } => Some(true),
                    Verdict::Contradicted { .. } => Some(false),
                    Verdict::Unsupported => None,
                };
                let inside: Vec<i64> = (0..3).filter(|a| *a >= cut).collect();
                // from_points::nothing_from_none, and X013 says so.
                assert_eq!(e.findings.iter().any(|f| f.code.to_string() == "X013"), inside.is_empty(), "{text}");
                assert!(!inside.is_empty() || said.is_none(), "{text}: {v:?}");
                // from_points::from_inside
                assert!(said.is_none_or(|b| inside.iter().any(|a| right(*a) == b)), "{text} {runs:?}: {v:?}");
                // from_points::one_wrong
                assert!(quantifier == "any" || inside.iter().all(|a| right(*a)) || said == Some(false), "{text} {runs:?}: {v:?}");
                met.insert((quantifier, said));
            }
        }
    }
    assert_eq!(met.len(), 6, "{met:?}");
}
