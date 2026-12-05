//! Judge: done from numbers alone, and the budget. Each call prints its row.

use mitra_factory::{Budget, Judge, Log, Spent, Stop, Tally, Tests};

fn tests(run: i64, failed: i64) -> Tests {
    Tests { run, failed, said: Log::default() }
}
fn tally(explained: i64, assumed: i64, contradicted: i64, unsupported: i64) -> Tally {
    Tally { explained, assumed, contradicted, unsupported, said: Log::default() }
}

/// Judge::holds, its row printed as the model writes it.
fn holds(t: &Tests, y: &Tally) -> bool {
    let h = Judge::holds(t, y);
    println!(
        "mitra: row Judge::holds (Tests {{ run: {}, failed: {}, said: Log {{ .. }}, .. }}, Tally {{ explained: {}, assumed: {}, contradicted: {}, unsupported: {}, said: Log {{ .. }} }}) -> {h}",
        t.run, t.failed, y.explained, y.assumed, y.contradicted, y.unsupported
    );
    h
}

/// Judge::over, its row printed as the model writes it.
fn over(b: &Budget, cycles: i64, stall: i64, s: &Spent) -> Option<Stop> {
    let o = Judge::over(b, cycles, stall, s);
    let shown = o.map_or("Option::None".into(), |s| format!("Option::Some(Stop::{})", s.name()));
    println!(
        "mitra: row Judge::over (Budget {{ cycles: {}, tokens: {}, seconds: {}, stall: {} }}, {cycles}, {stall}, Spent {{ tokens: {}, seconds: {} }}) -> {shown}",
        b.cycles, b.tokens, b.seconds, b.stall, s.tokens, s.seconds
    );
    o
}

#[test]
fn holds_examples() {
    assert!(holds(&tests(3, 0), &tally(2, 0, 0, 0)));
    assert!(!holds(&tests(0, 0), &tally(2, 0, 0, 0)));
    assert!(!holds(&tests(3, 0), &tally(2, 1, 0, 0)));
    assert!(!holds(&tests(3, 0), &tally(2, 0, 0, 1)));
}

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

#[test]
fn holds_only_when_explained() {
    for a in 0..2 {
        for c in 0..2 {
            for u in 0..2 {
                let y = tally(3, a, c, u);
                let h = holds(&tests(2, 0), &y);
                assert!(!h || (a == 0 && c == 0 && u == 0));
                assert_eq!(h, a + c + u == 0);
            }
        }
    }
}

#[test]
fn over_within_budget() {
    let b = Budget { cycles: 3, tokens: 100, seconds: 60, stall: 2 };
    for cycles in [0, 2, 3, 4] {
        for stall in [0, 1, 2] {
            for (tokens, seconds) in [(0, 0), (99, 59), (100, 0), (0, 60), (150, 90)] {
                let s = Spent { tokens, seconds };
                let o = over(&b, cycles, stall, &s);
                assert!(o.is_some() || (cycles < b.cycles && s.tokens < b.tokens && s.seconds < b.seconds && stall < b.stall));
                if stall >= b.stall {
                    assert_eq!(o, Some(Stop::Stalled));
                }
            }
        }
    }
    assert_eq!(over(&b, 0, 0, &Spent::default()), None);
    assert_eq!(over(&b, 3, 0, &Spent::default()), Some(Stop::OutOfBudget));
}
