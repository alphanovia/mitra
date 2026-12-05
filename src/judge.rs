//! How the factory judges, from numbers alone (`src/judge.mitra`).

use crate::model::*;

/// The judge's functions, from numbers alone.
pub struct Judge;

impl Judge {
    // mitra: implements Judge::holds
    /// Some test ran, none failed, and Mitra explains everything it judges.
    pub fn holds(t: &Tests, y: &Tally) -> bool {
        t.run > 0 && t.failed == 0 && y.assumed == 0 && y.contradicted == 0 && y.unsupported == 0
    }

    // mitra: implements Judge::over
    /// Whether the budget stops the run before another session.
    pub fn over(b: &Budget, cycles: i64, stall: i64, s: &Spent) -> Option<Stop> {
        if stall >= b.stall {
            Some(Stop::Stalled)
        } else if cycles >= b.cycles || s.tokens >= b.tokens || s.seconds >= b.seconds {
            Some(Stop::OutOfBudget)
        } else {
            None
        }
    }
}
