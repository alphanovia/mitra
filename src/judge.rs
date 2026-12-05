//! How the factory judges, from numbers alone (judge.mitra).

use crate::model::{Budget, Spent, Stop, Tally, Tests};

/// Some test ran, none failed, and Mitra explains everything it judges.
// mitra: implements Judge::holds
pub fn holds(t: &Tests, y: &Tally) -> bool {
    t.run > 0 && t.failed == 0 && y.assumed == 0 && y.contradicted == 0 && y.unsupported == 0
}

/// Whether the budget stops the run before another session: a stall
/// first, then cycles, tokens or seconds.
// mitra: implements Judge::over
pub fn over(b: &Budget, cycles: u64, stall: u64, s: &Spent) -> Option<Stop> {
    if stall >= b.stall {
        Some(Stop::Stalled)
    } else if cycles >= b.cycles || s.tokens >= b.tokens || s.seconds >= b.seconds {
        Some(Stop::OutOfBudget)
    } else {
        None
    }
}
