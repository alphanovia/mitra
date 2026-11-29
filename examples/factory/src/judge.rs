//! Whether the code meets the goal (see judge.mitra).

use crate::vocabulary::{Goal, Tally, TestReport};

pub struct Judge;

impl Judge {
    // mitra: implements Judge::met
    pub fn met(g: Goal, t: Tally, r: &TestReport) -> bool {
        t.contradicted == 0 && t.unsupported == 0 && (g.accept_assumed || t.assumed == 0) && r.failed == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vocabulary::Diagnostics;

    fn tally(e: i64, a: i64, c: i64, u: i64) -> Tally {
        Tally { explained: e, assumed: a, contradicted: c, unsupported: u }
    }
    fn tests(failed: i64) -> TestReport {
        TestReport { run: 3, failed, said: Diagnostics::default() }
    }
    const STRICT: Goal = Goal { accept_assumed: false };
    const LENIENT: Goal = Goal { accept_assumed: true };

    // mitra: supports Judge::strict
    #[test]
    fn met_only_when_all_explained_and_tests_pass() {
        mitra::check_eq!(Judge::met(STRICT, tally(4, 0, 0, 0), &tests(0)), true);
        mitra::check_eq!(Judge::met(STRICT, tally(4, 1, 0, 0), &tests(0)), false);
        mitra::check_eq!(Judge::met(LENIENT, tally(4, 1, 0, 0), &tests(0)), true);
        mitra::check_eq!(Judge::met(LENIENT, tally(4, 0, 1, 0), &tests(0)), false);
        mitra::check_eq!(Judge::met(LENIENT, tally(4, 0, 0, 1), &tests(0)), false);
        mitra::check_eq!(Judge::met(LENIENT, tally(4, 0, 0, 0), &tests(1)), false);
    }
}
