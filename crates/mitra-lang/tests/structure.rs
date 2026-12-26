//! What stands on what (`src/structure.rs`), read from the links alone.

use mitra_lang::parse::parse;
use mitra_lang::structure::{dangling, unsaid};

/// The claims of `standing` in src/structure.mitra, at every model of five
/// promises in two parts where each rests on any of those before it: the
/// error of the first, which rests on nothing, says how many stand on it.
#[test]
fn what_stands_on_a_promise_is_counted_once() {
    let pairs: Vec<(usize, usize)> = (1..5).flat_map(|a| (0..a).map(move |b| (a, b))).collect();
    let mut met = std::collections::BTreeSet::new();
    for bits in 0..1u32 << pairs.len() {
        let links: Vec<(usize, usize)> = pairs.iter().enumerate().filter(|(k, _)| bits >> k & 1 == 1).map(|(_, l)| *l).collect();
        // Promises 0 to 2 are the part `a`'s, 3 and 4 the part `b`'s, which
        // requires each of `a`'s.
        let ensure = |n: usize| {
            let from: Vec<String> = links.iter().filter(|(a, _)| *a == n).map(|(_, b)| if n > 2 && *b < 3 { format!("r{b}") } else { format!("e{b}") }).collect();
            let from = if from.is_empty() { String::new() } else { format!(" from ({})", from.join(", ")) };
            format!("ensure e{n}: \"e{n}\"{from};")
        };
        let text = format!(
            "subject a {{ {} {} {} }} subject b {{ require r0: a::e0; require r1: a::e1; require r2: a::e2; {} {} }}",
            ensure(0), ensure(1), ensure(2), ensure(3), ensure(4)
        );
        // The least set with the first in it (standing::itself) that holds
        // each promise resting on one it holds (standing::through), so none
        // that rests on none of them (standing::only).
        let up = (0..1u32 << 5)
            .filter(|s| s & 1 == 1 && links.iter().all(|(a, b)| s >> b & 1 == 0 || s >> a & 1 == 1))
            .min_by_key(|s| s.count_ones())
            .unwrap();
        for p in 1..5 {
            assert!(up >> p & 1 == 0 || links.iter().any(|(a, b)| *a == p && up >> b & 1 == 1), "{text}");
        }
        let errors = dangling(&parse(&text).unwrap());
        let first = errors.iter().find(|e| e.at.to_string() == "a::e0").unwrap_or_else(|| panic!("{text}"));
        let said = first.message.lines().find(|l| l.contains("stand")).and_then(|l| l.split_whitespace().nth(2)?.parse().ok()).unwrap_or(0);
        assert_eq!(said, up.count_ones() - 1, "{text}\n{}", first.message);
        // standing::once
        assert!(said as usize <= links.len(), "{text}");
        met.insert(said);
    }
    assert_eq!(met.len(), 5, "{met:?}");
}

/// The claims of `dangling` in src/structure.mitra, at every four promises,
/// each of a subject or an environment, each with a `from` or none.
#[test]
fn a_promise_on_nothing_is_said_and_no_other() {
    for bits in 0..1u32 << 8 {
        let on = |k: u32| bits >> k & 1 == 1;
        let parts: Vec<String> = (0..4)
            .map(|k| {
                let kind = if on(k) { "environment" } else { "subject" };
                let from = if on(k + 4) { " from (f::c)" } else { "" };
                format!("{kind} p{k} {{ fn f(n: integer) -> m: integer where {{ claim c: m >= n; }} ensure e: \"e\"{from}; }}")
            })
            .collect();
        // And one built on them all, which rests on something.
        let built = "subject top { require r0: p0::e; require r1: p1::e; require r2: p2::e; require r3: p3::e; ensure e: \"e\" from (r0, r1, r2, r3); }";
        let text = format!("{} {built}", parts.join(" "));
        let mut said: Vec<String> = dangling(&parse(&text).unwrap()).iter().map(|e| format!("{} {}", e.code, e.at)).collect();
        said.sort();
        // dangling::each_said, dangling::no_other
        let nothing: Vec<String> = (0..4).filter(|k| !on(k + 4)).map(|k| format!("M043 p{k}::e")).collect();
        assert_eq!(said, nothing, "{text}");
    }
}

/// The claims of `unsaid` in src/structure.mitra, at a function of each
/// kind of part, with and without a body, each kind of word in its `where`
/// body, and a test that calls it.
#[test]
fn a_function_nothing_is_said_of_is_an_error() {
    for kind in ["subject", "environment"] {
        for body in ["", "{ n }", "{ if n > 0 { 1 } else { _ } }"] {
            // An environment's function has no body.
            if kind == "environment" && !body.is_empty() {
                continue;
            }
            for items in ["", "claim c: m == n;", "fact (1) -> 1;", "rule r: |- all x in (n: 0..2): correct(f, x);", "claim c: m == n; fact (1) -> 1;"] {
                for called in ["", "evals played { test t { when let m = p::f(1); then m == 1; } }"] {
                    let end = if body.is_empty() && items.is_empty() { ";".to_string() } else if items.is_empty() { String::new() } else { format!(" where {{ {items} }}") };
                    let text = format!("{kind} p {{ fn f(n: integer) -> m: integer {body}{end} {called} }}");
                    let said: Vec<String> = unsaid(&parse(&text).unwrap_or_else(|e| panic!("{text}: {e:?}"))).iter().map(|e| format!("{} {}", e.code, e.at)).collect();
                    // unsaid::any_word, unsaid::world_bare, unsaid::bare
                    let bare = kind == "subject" && body.is_empty() && items.is_empty();
                    assert_eq!(said, if bare { vec!["M044 p::f"] } else { vec![] }, "{text}");
                }
            }
        }
    }
}
