//! How the factory judges, from numbers alone (see judge.mitra).

use crate::vocabulary::{Budget, Spent, Stop, Tally, Tests};

// mitra: implements Judge
pub struct Judge;

impl Judge {
    // mitra: implements Judge::holds
    pub fn holds(t: &Tests, y: &Tally) -> bool {
        t.run > 0 && t.failed == 0 && y.assumed == 0 && y.contradicted == 0 && y.unsupported == 0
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

    fn tests(run: i64, failed: i64) -> Tests {
        Tests { run, failed, ..Tests::default() }
    }
    fn tally(e: i64, a: i64, c: i64, u: i64) -> Tally {
        Tally { explained: e, assumed: a, contradicted: c, unsupported: u, said: Log::default() }
    }

    // mitra: supports Judge::strict
    #[test]
    fn holds_only_when_tested_and_everything_explained() {
        mitra::check_eq!(Judge::holds(&tests(3, 0), &tally(2, 0, 0, 0)), true);
        mitra::check_eq!(Judge::holds(&tests(0, 0), &tally(2, 0, 0, 0)), false);
        mitra::check_eq!(Judge::holds(&tests(3, 1), &tally(2, 0, 0, 0)), false);
        mitra::check_eq!(Judge::holds(&tests(3, 0), &tally(2, 1, 0, 0)), false);
        mitra::check_eq!(Judge::holds(&tests(3, 0), &tally(2, 0, 1, 0)), false);
        mitra::check_eq!(Judge::holds(&tests(3, 0), &tally(2, 0, 0, 1)), false);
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
