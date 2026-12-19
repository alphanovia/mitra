//! A030: a body with no value at some inputs that no claim nor example
//! showed (gap 30, 2026-12-19): `now - c`, `depth + 1` on i64 were
//! found only when a claim read them.

use mitra_lang::agree::{agree, Settings};
use mitra_lang::check::check;
use mitra_lang::parse::parse;

fn findings(text: &str) -> Vec<String> {
    let model = parse(text).unwrap();
    assert_eq!(check(&model), vec![], "{text}");
    let (_, found) = agree(&model, &Settings::default());
    found.iter().map(|f| f.to_string()).collect()
}

#[test]
fn an_overflow_no_claim_reads_is_said() {
    let text = "subject Hooks {
    fn fresh(now: i64, signed_at: i64) -> ok: bool {
        if now >= signed_at { now - signed_at <= 300 } else { signed_at - now <= 300 }
    } where {
        examples { (1000, 900) -> true }
    }
    fn child(parent_depth: i64) -> d: i64 { parent_depth + 1 } where {
        examples { (1) -> 2 }
    }
    fn regret(now: i64, c: i64) -> r: i64 { now - c }
}";
    let found = findings(text);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found.iter().all(|f| f.starts_with("finding[A030]: the body has no value at ")), "{found:?}");
    assert!(found.iter().any(|f| f.contains("parent_depth = 9223372036854775807") && f.contains("Hooks::child")), "{found:?}");
    assert!(found.iter().any(|f| f.contains("is past `i64`") && f.contains("Hooks::regret")), "{found:?}");
}

#[test]
fn a_guarded_body_or_one_a_claim_reads_is_not() {
    // Guarded: a value everywhere.
    let text = "subject Hooks {
    fn child(parent_depth: i64) -> d: i64 { if parent_depth < 100 { parent_depth + 1 } else { 100 } }
}";
    assert_eq!(findings(text), Vec::<String>::new());
    // A claim already says it (A001): said once.
    let text = "subject Gate {
    fn earn(n: i64) -> m: i64 { n + 1 } where { claim up: m > n; }
}";
    let found = findings(text);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("finding[A001]"), "{found:?}");
}
