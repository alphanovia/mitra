//! Judge: done from numbers alone, and the budget.

use mitra_factory::{Budget, Judge, Log, Spent, Stop, Tally, Tests};

fn tests(run: i64, failed: i64) -> Tests {
    Tests { run, failed, said: Log::default() }
}
fn tally(explained: i64, assumed: i64, contradicted: i64, unsupported: i64) -> Tally {
    Tally { explained, assumed, contradicted, unsupported, said: Log::default() }
}
fn show_tests(t: &Tests) -> String {
    format!("Tests {{ run: {}, failed: {}, said: Log {{ .. }}, .. }}", t.run, t.failed)
}
fn show_tally(y: &Tally) -> String {
    format!(
        "Tally {{ explained: {}, assumed: {}, contradicted: {}, unsupported: {}, said: Log {{ .. }} }}",
        y.explained, y.assumed, y.contradicted, y.unsupported
    )
}
/// Judge::holds, its row printed.
fn holds(t: &Tests, y: &Tally) -> bool {
    let h = Judge::holds(t, y);
    println!("mitra: row Judge::holds ({}, {}) -> {h}", show_tests(t), show_tally(y));
    h
}
fn show_stop(o: &Option<Stop>) -> String {
    match o {
        None => "Option::None".into(),
        Some(s) => format!("Option::Some(Stop::{})", s.name()),
    }
}
/// Judge::over, its row printed.
fn over(b: &Budget, cycles: i64, stall: i64, s: &Spent) -> Option<Stop> {
    let o = Judge::over(b, cycles, stall, s);
    println!(
        "mitra: row Judge::over (Budget {{ cycles: {}, tokens: {}, seconds: {}, stall: {} }}, {cycles}, {stall}, Spent {{ tokens: {}, seconds: {} }}) -> {}",
        b.cycles, b.tokens, b.seconds, b.stall, s.tokens, s.seconds, show_stop(&o)
    );
    o
}

// mitra: supports Judge::strict
#[test]
fn holds_examples() {
    assert!(holds(&tests(3, 0), &tally(2, 0, 0, 0)));
    assert!(!holds(&tests(0, 0), &tally(2, 0, 0, 0)));
    assert!(!holds(&tests(3, 0), &tally(2, 1, 0, 0)));
    assert!(!holds(&tests(3, 0), &tally(2, 0, 0, 1)));
}

// mitra: supports Judge::strict
#[test]
fn holds_only_when_tested() {
    for run in 0..4 {
        for failed in 0..3 {
            let h = holds(&tests(run, failed), &tally(1, 0, 0, 0));
            assert!(!h || (run > 0 && failed == 0), "run {run} failed {failed}");
        }
    }
    // A build that failed is a failed test: never done.
    assert!(!holds(&tests(0, 1), &tally(5, 0, 0, 0)));
}

// mitra: supports Judge::strict
#[test]
fn holds_only_when_explained() {
    for a in 0..2 {
        for c in 0..2 {
            for u in 0..2 {
                let h = holds(&tests(4, 0), &tally(3, a, c, u));
                assert_eq!(h, a == 0 && c == 0 && u == 0, "assumed {a} contradicted {c} unsupported {u}");
            }
        }
    }
}

// mitra: supports Judge::bounded
#[test]
fn over_within_budget() {
    let b = Budget { cycles: 3, tokens: 100, seconds: 60, stall: 2 };
    assert_eq!(over(&b, 0, 0, &Spent { tokens: 0, seconds: 0 }), None);
    assert_eq!(over(&b, 3, 0, &Spent { tokens: 0, seconds: 0 }), Some(Stop::OutOfBudget));
    assert_eq!(over(&b, 1, 0, &Spent { tokens: 100, seconds: 0 }), Some(Stop::OutOfBudget));
    assert_eq!(over(&b, 1, 0, &Spent { tokens: 10, seconds: 61 }), Some(Stop::OutOfBudget));
    assert_eq!(over(&b, 1, 2, &Spent { tokens: 0, seconds: 0 }), Some(Stop::Stalled));
    for cycles in 0..5 {
        for stall in 0..4 {
            for (tokens, seconds) in [(0, 0), (99, 59), (100, 0), (0, 60), (500, 500)] {
                let s = Spent { tokens, seconds };
                let o = over(&b, cycles, stall, &s);
                assert!(
                    o.is_some() || (cycles < b.cycles && s.tokens < b.tokens && s.seconds < b.seconds && stall < b.stall),
                    "within: {cycles} {stall} {s:?}"
                );
            }
        }
    }
}
