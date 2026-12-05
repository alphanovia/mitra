use mitra_factory::judge::{holds, over};
use mitra_factory::*;

fn tests(run: u64, failed: u64) -> Tests {
    Tests { run, failed, said: Log::default() }
}
fn tally(explained: u64, assumed: u64, contradicted: u64, unsupported: u64) -> Tally {
    Tally { explained, assumed, contradicted, unsupported, said: Log::default() }
}

// mitra: supports Judge::holds
#[test]
fn holds_examples() {
    let rows = [
        (tests(3, 0), tally(2, 0, 0, 0), true),
        (tests(0, 0), tally(2, 0, 0, 0), false),
        (tests(3, 0), tally(2, 1, 0, 0), false),
        (tests(3, 0), tally(2, 0, 0, 1), false),
    ];
    for (t, y, want) in rows {
        let h = holds(&t, &y);
        println!(
            "mitra: row Judge::holds (Tests {{ run: {}, failed: {} }}, Tally {{ explained: {}, assumed: {}, contradicted: {}, unsupported: {} }}) -> {}",
            t.run, t.failed, y.explained, y.assumed, y.contradicted, y.unsupported, h
        );
        assert_eq!(h, want);
    }
}

fn grid() -> Vec<(Tests, Tally)> {
    let mut v = vec![];
    for run in 0..3 {
        for failed in 0..2 {
            for a in 0..2 {
                for c in 0..2 {
                    for u in 0..2 {
                        v.push((tests(run, failed), tally(1, a, c, u)));
                    }
                }
            }
        }
    }
    v
}

// mitra: supports Judge::holds::tested
#[test]
fn holds_only_when_tested() {
    for (t, y) in grid() {
        let h = holds(&t, &y);
        println!("mitra: row Judge::holds (Tests {{ run: {}, failed: {} }}, ..) -> {}", t.run, t.failed, h);
        assert!(!h || (t.run > 0 && t.failed == 0));
    }
}

// mitra: supports Judge::holds::explained
#[test]
fn holds_only_when_explained() {
    for (t, y) in grid() {
        let h = holds(&t, &y);
        println!(
            "mitra: row Judge::holds (.., Tally {{ assumed: {}, contradicted: {}, unsupported: {} }}) -> {}",
            y.assumed, y.contradicted, y.unsupported, h
        );
        assert!(!h || (y.assumed == 0 && y.contradicted == 0 && y.unsupported == 0));
    }
}

// mitra: supports Judge::over::within
#[test]
fn over_within_budget() {
    let b = Budget { cycles: 2, tokens: 100, seconds: 60, stall: 2 };
    for cycles in 0..4 {
        for stall in 0..4 {
            for tokens in [0, 99, 100, 150] {
                for seconds in [0, 59, 60, 90] {
                    let s = Spent { tokens, seconds };
                    let o = over(&b, cycles, stall, &s);
                    println!("mitra: row Judge::over ({b:?}, {cycles}, {stall}, {s:?}) -> {o:?}");
                    assert!(
                        o.is_some()
                            || (cycles < b.cycles && s.tokens < b.tokens && s.seconds < b.seconds && stall < b.stall)
                    );
                    if stall >= b.stall {
                        assert_eq!(o, Some(Stop::Stalled));
                    }
                }
            }
        }
    }
}
