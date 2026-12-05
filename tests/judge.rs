use mitra_factory::judge::{holds, over};
use mitra_factory::*;

fn tests(run: u64, failed: u64) -> Tests {
    Tests { run, failed, said: Log::default() }
}

fn tally(assumed: u64, contradicted: u64, unsupported: u64) -> Tally {
    Tally { explained: 2, assumed, contradicted, unsupported, said: Log::default() }
}

fn row(t: &Tests, y: &Tally) -> bool {
    let h = holds(t, y);
    println!(
        "mitra: row Judge::holds (Tests {{ run: {}, failed: {}, said: Log {{ .. }}, .. }}, Tally {{ explained: {}, assumed: {}, contradicted: {}, unsupported: {}, said: Log {{ .. }} }}) -> {h}",
        t.run, t.failed, y.explained, y.assumed, y.contradicted, y.unsupported
    );
    h
}

/// Every pair of tests and tallies with counts 0 to 2.
fn all() -> Vec<(Tests, Tally)> {
    let mut v = vec![];
    for run in 0..3 {
        for failed in 0..3 {
            for a in 0..3 {
                for c in 0..3 {
                    for u in 0..3 {
                        v.push((tests(run, failed), tally(a, c, u)));
                    }
                }
            }
        }
    }
    v
}

#[test]
fn holds_examples() {
    let rows = [
        (tests(3, 0), tally(0, 0, 0), true),
        (tests(0, 0), tally(0, 0, 0), false),
        (tests(3, 0), tally(1, 0, 0), false),
        (tests(3, 0), tally(0, 0, 1), false),
    ];
    for (t, y, want) in rows {
        assert_eq!(row(&t, &y), want);
    }
}

#[test]
fn holds_only_when_tested() {
    for (t, y) in all() {
        assert!(!row(&t, &y) || (t.run > 0 && t.failed == 0));
    }
}

#[test]
fn holds_only_when_explained() {
    for (t, y) in all() {
        assert!(!row(&t, &y) || (y.assumed == 0 && y.contradicted == 0 && y.unsupported == 0));
    }
}

#[test]
fn over_within_budget() {
    let b = Budget { cycles: 2, tokens: 100, seconds: 60, stall: 2 };
    for cycles in 0..4 {
        for stall in 0..4 {
            for tokens in [0, 99, 100, 150] {
                for seconds in [0, 59, 60, 90] {
                    let s = Spent { tokens, seconds };
                    let o = over(&b, cycles, stall, &s);
                    let shown = match o {
                        Some(x) => format!("Option::Some(Stop::{x:?})"),
                        None => "Option::None".into(),
                    };
                    println!("mitra: row Judge::over ({b:?}, {cycles}, {stall}, {s:?}) -> {shown}");
                    let within = cycles < b.cycles && tokens < b.tokens && seconds < b.seconds && stall < b.stall;
                    assert!(o.is_some() || within);
                    let want = if stall >= b.stall {
                        Some(Stop::Stalled)
                    } else if within {
                        None
                    } else {
                        Some(Stop::OutOfBudget)
                    };
                    assert_eq!(o, want);
                }
            }
        }
    }
}
