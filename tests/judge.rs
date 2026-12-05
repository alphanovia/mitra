//! Judge (src/judge.mitra): from numbers alone.
//! Each test here is seen by a review in evidence.mitra; Mitra lists
//! those that print no row as R004, which only lists them.

use mitra_factory::judge::{holds, over};
use mitra_factory::model::*;

fn tests(run: i64, failed: i64) -> Tests {
    Tests { run, failed, said: Log::default() }
}

fn tally(explained: i64, assumed: i64, contradicted: i64, unsupported: i64) -> Tally {
    Tally { explained, assumed, contradicted, unsupported, said: Log::default() }
}

#[test]
fn holds_examples() {
    let cases = [
        (tests(3, 0), tally(2, 0, 0, 0), true),
        (tests(0, 0), tally(2, 0, 0, 0), false),
        (tests(3, 0), tally(2, 1, 0, 0), false),
        (tests(3, 0), tally(2, 0, 0, 1), false),
    ];
    for (t, y, want) in cases {
        let got = holds(&t, &y);
        println!("holds(tests {}/{} failed, tally {:?}) -> {got}", t.run, t.failed, (y.explained, y.assumed, y.contradicted, y.unsupported));
        assert_eq!(got, want);
    }
}

#[test]
fn holds_only_when_tested() {
    for run in 0..4 {
        for failed in 0..3 {
            let h = holds(&tests(run, failed), &tally(1, 0, 0, 0));
            assert!(!h || (run > 0 && failed == 0), "run {run} failed {failed}");
            assert_eq!(h, run > 0 && failed == 0);
        }
    }
}

#[test]
fn holds_only_when_explained() {
    for a in 0..3 {
        for c in 0..3 {
            for u in 0..3 {
                let h = holds(&tests(4, 0), &tally(7, a, c, u));
                assert!(!h || (a == 0 && c == 0 && u == 0), "{a} {c} {u}");
                assert_eq!(h, a == 0 && c == 0 && u == 0);
            }
        }
    }
}

#[test]
fn over_within_budget() {
    let b = Budget { cycles: 3, tokens: 100, seconds: 50, stall: 2 };
    for cycles in 0..5 {
        for stall in 0..4 {
            for tokens in [0, 99, 100, 150] {
                for seconds in [0, 49, 50] {
                    let s = Spent { tokens, seconds };
                    let o = over(&b, cycles, stall, &s);
                    let shown = match o {
                        None => "Option::None".to_string(),
                        Some(s) => format!("Option::Some(Stop::{s:?})"),
                    };
                    println!(
                        "mitra: row Judge::over (Budget {{ cycles: 3, tokens: 100, seconds: 50, stall: 2 }}, {cycles}, {stall}, Spent {{ tokens: {tokens}, seconds: {seconds} }}) -> {shown}"
                    );
                    let within = cycles < b.cycles && tokens < b.tokens && seconds < b.seconds && stall < b.stall;
                    assert!(o.is_some() || within);
                    assert_eq!(o.is_none(), within);
                    if stall >= b.stall {
                        assert_eq!(o, Some(Stop::Stalled));
                    } else if !within {
                        assert_eq!(o, Some(Stop::OutOfBudget));
                    }
                }
            }
        }
    }
}
