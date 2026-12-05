//! Judge (src/judge.mitra): from numbers alone. Each test here is seen
//! by a review in evidence.mitra.
//! Each prints the rows it saw (tests/rows).

mod rows;

use rows::row;

use mitra_factory::judge::{holds, over};
use mitra_factory::model::*;

fn tests(run: i64, failed: i64) -> Tests {
    Tests { run, failed, said: Log::default() }
}

fn tally(assumed: i64, contradicted: i64, unsupported: i64) -> Tally {
    Tally { explained: 2, assumed, contradicted, unsupported, said: Log::default() }
}

/// Every combination of a few test and tally counts.
fn cases() -> Vec<(Tests, Tally)> {
    let mut out = vec![];
    for (run, failed) in [(0, 0), (3, 0), (3, 1), (0, 1)] {
        for (a, c, u) in [(0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1)] {
            out.push((tests(run, failed), tally(a, c, u)));
        }
    }
    out
}

#[test]
fn holds_examples() {
    for (t, y, want) in [
        (tests(3, 0), tally(0, 0, 0), true),
        (tests(0, 0), tally(0, 0, 0), false),
        (tests(3, 0), tally(1, 0, 0), false),
        (tests(3, 0), tally(0, 0, 1), false),
    ] {
        let h = holds(&t, &y);
        row("Judge::holds", &[&t, &y], &h);
        assert_eq!(h, want);
    }
}

#[test]
fn holds_only_when_tested() {
    for (t, y) in cases() {
        row("Judge::holds", &[&t, &y], &holds(&t, &y));
        assert!(!holds(&t, &y) || (t.run > 0 && t.failed == 0), "{t:?} {y:?}");
    }
    assert!(!holds(&tests(3, 1), &tally(0, 0, 0)));
}

#[test]
fn holds_only_when_explained() {
    for (t, y) in cases() {
        row("Judge::holds", &[&t, &y], &holds(&t, &y));
        assert!(!holds(&t, &y) || (y.assumed == 0 && y.contradicted == 0 && y.unsupported == 0), "{t:?} {y:?}");
    }
    assert!(!holds(&tests(3, 0), &tally(0, 1, 0)));
}

#[test]
fn over_within_budget() {
    let b = Budget { cycles: 3, tokens: 100, seconds: 50, stall: 2 };
    for cycles in [0, 2, 3] {
        for stall in [0, 1, 2] {
            for (tokens, seconds) in [(0, 0), (99, 49), (100, 0), (0, 50), (150, 70)] {
                let o = over(&b, cycles, stall, &Spent { tokens, seconds });
                let shown = o.map_or("Option::None".to_string(), |s| format!("Option::Some(Stop::{s:?})"));
                println!(
                    "mitra: row Judge::over (Budget {{ cycles: 3, tokens: 100, seconds: 50, stall: 2 }}, {cycles}, {stall}, Spent {{ tokens: {tokens}, seconds: {seconds} }}) -> {shown}"
                );
                assert!(o.is_some() || (cycles < b.cycles && tokens < b.tokens && seconds < b.seconds && stall < b.stall));
                let want = if stall >= 2 {
                    Some(Stop::Stalled)
                } else if cycles >= 3 || tokens >= 100 || seconds >= 50 {
                    Some(Stop::OutOfBudget)
                } else {
                    None
                };
                assert_eq!(o, want);
            }
        }
    }
}
