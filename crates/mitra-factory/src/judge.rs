//! How the factory judges, from numbers alone (see judge.mitra).

use crate::vocabulary::{Budget, Spent, Stop, Tally, Tests};

// mitra: implements Judge
pub struct Judge;

impl Judge {
    // mitra: implements Judge::holds
    /// A working, verified and validated program: what Mitra only asks
    /// to review (assumed, unsupported) is advice and does not count.
    pub fn holds(t: &Tests, y: &Tally) -> bool {
        t.run > 0 && t.failed == 0 && t.lint == 0 && y.contradicted == 0 && y.unmeasured == 0
    }

    // mitra: implements Judge::over
    pub fn over(b: Budget, cycles: i64, stall: i64, s: Spent) -> Option<Stop> {
        if stall >= b.stall {
            Some(Stop::Stalled)
        } else if cycles >= b.cycles || s.tokens >= b.tokens || s.seconds >= b.seconds {
            Some(Stop::OutOfBudget)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vocabulary::Log;

    fn tests(run: i64, failed: i64, lint: i64) -> Tests {
        Tests { run, failed, lint, ..Tests::default() }
    }
    fn tally(a: i64, c: i64, u: i64, unmeasured: i64) -> Tally {
        Tally { explained: 2, assumed: a, contradicted: c, unsupported: u, unmeasured, said: Log::default() }
    }

    // mitra: supports Judge::strict
    #[test]
    fn holds_on_a_clean_tested_consistent_validated_build() {
        let cases = [
            (tests(3, 0, 0), tally(1, 0, 1, 0), true),
            (tests(0, 0, 0), tally(0, 0, 0, 0), false),
            (tests(3, 1, 0), tally(0, 0, 0, 0), false),
            (tests(3, 0, 1), tally(0, 0, 0, 0), false),
            (tests(3, 0, 0), tally(0, 1, 0, 0), false),
            (tests(3, 0, 0), tally(0, 0, 0, 1), false),
        ];
        for (t, y, want) in cases {
            mitra::check_eq!(Judge::holds(&t, &y), want);
        }
    }

    // mitra: supports Judge::bounded
    #[test]
    fn the_budget_stops_the_run() {
        let b = Budget { cycles: 4, tokens: 1000, seconds: 600, stall: 2 };
        let s = |tokens, seconds| Spent { tokens, seconds };
        mitra::check_eq!(Judge::over(b, 1, 0, s(10, 10)), None);
        mitra::check_eq!(Judge::over(b, 4, 0, s(10, 10)), Some(Stop::OutOfBudget));
        mitra::check_eq!(Judge::over(b, 1, 0, s(1000, 10)), Some(Stop::OutOfBudget));
        mitra::check_eq!(Judge::over(b, 1, 0, s(10, 600)), Some(Stop::OutOfBudget));
        mitra::check_eq!(Judge::over(b, 1, 2, s(10, 10)), Some(Stop::Stalled));
        mitra::check_eq!(Judge::over(b, 4, 2, s(10, 10)), Some(Stop::Stalled));
    }
}
