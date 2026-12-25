//! What stands on what (`src/structure.rs`), read from the links alone.

use mitra_lang::parse::parse;
use mitra_lang::structure::dangling;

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
