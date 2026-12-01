//! Whether the code meets the goal (see judge.mitra).

use crate::vocabulary::{Goal, Tally, TestReport};

pub struct Judge;

impl Judge {
    // mitra: implements Judge::met
    pub fn met(g: Goal, t: Tally, r: &TestReport, reviewed: bool) -> bool {
        t.contradicted == 0 && t.unsupported == 0 && (g.accept_assumed || t.assumed == 0) && r.run > 0 && r.failed == 0 && (!g.reviewed || reviewed)
    }

    // mitra: implements Judge::kept_tests
    /// Every test that passed at the floor passes still, by name, unless
    /// something fails: passing tests are not deleted (nor ignored, nor
    /// renamed away) to meet the goal, over one turn or several.
    pub fn kept_tests(floor: &TestReport, after: &TestReport) -> bool {
        after.failed > 0 || Lists::covers(&after.passed, &floor.passed)
    }
}

pub struct Lists;

impl Lists {
    // mitra: implements Lists::has
    pub fn has<T: PartialEq>(xs: &[T], x: &T) -> bool {
        xs.iter().any(|y| y == x)
    }

    // mitra: implements Lists::covers
    pub fn covers<T: PartialEq>(big: &[T], small: &[T]) -> bool {
        small.iter().all(|x| Lists::has(big, x))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vocabulary::{Diagnostics, TestName};

    fn tally(e: i64, a: i64, c: i64, u: i64) -> Tally {
        Tally { explained: e, assumed: a, contradicted: c, unsupported: u }
    }
    fn tests(failed: i64) -> TestReport {
        TestReport { run: 3, failed, passed: vec![], said: Diagnostics::default() }
    }
    const STRICT: Goal = Goal { accept_assumed: false, reviewed: false };
    const LENIENT: Goal = Goal { accept_assumed: true, reviewed: false };
    const REVIEWED: Goal = Goal { accept_assumed: true, reviewed: true };

    // mitra: supports Judge::strict
    #[test]
    fn met_only_when_all_explained_tests_pass_and_reviewed() {
        mitra::check_eq!(Judge::met(STRICT, tally(4, 0, 0, 0), &tests(0), false), true);
        mitra::check_eq!(Judge::met(STRICT, tally(4, 1, 0, 0), &tests(0), false), false);
        mitra::check_eq!(Judge::met(LENIENT, tally(4, 1, 0, 0), &tests(0), false), true);
        mitra::check_eq!(Judge::met(LENIENT, tally(4, 0, 1, 0), &tests(0), false), false);
        mitra::check_eq!(Judge::met(LENIENT, tally(4, 0, 0, 1), &tests(0), false), false);
        mitra::check_eq!(Judge::met(LENIENT, tally(4, 0, 0, 0), &tests(1), false), false);
        mitra::check_eq!(Judge::met(REVIEWED, tally(4, 0, 0, 0), &tests(0), false), false);
        mitra::check_eq!(Judge::met(REVIEWED, tally(4, 0, 0, 0), &tests(0), true), true);
        let none = TestReport { run: 0, ..tests(0) };
        mitra::check_eq!(Judge::met(LENIENT, tally(4, 0, 0, 0), &none, true), false);
    }

    fn report(failed: i64, passed: &[&str]) -> TestReport {
        TestReport { run: passed.len() as i64 + failed, failed, passed: passed.iter().map(|n| TestName(n.to_string())).collect(), said: Diagnostics::default() }
    }

    // Plain asserts: a row would show every name as `TestName { .. }`.
    // mitra: supports Judge::no_tests_dropped
    #[test]
    fn passing_tests_are_not_dropped() {
        let floor = report(0, &["a", "b", "c"]);
        assert!(!Judge::kept_tests(&floor, &report(0, &["a", "b"])));
        assert!(!Judge::kept_tests(&floor, &report(0, &["a", "b", "d"])), "one swapped for another");
        assert!(Judge::kept_tests(&floor, &report(0, &["c", "a", "b"])));
        assert!(Judge::kept_tests(&floor, &report(0, &["a", "b", "c", "d"])));
        assert!(Judge::kept_tests(&floor, &report(1, &[])), "a broken build is kept, to be mended");
    }

    // mitra: supports Lists::finds
    #[test]
    fn lists_are_searched() {
        let none: &[i64] = &[];
        mitra::check_eq!(Lists::has(&[1, 2][..], &2), true);
        mitra::check_eq!(Lists::has(&[1, 2][..], &3), false);
        mitra::check_eq!(Lists::has(none, &1), false);
        mitra::check_eq!(Lists::covers(&[1, 2, 3][..], &[3, 1][..]), true);
        mitra::check_eq!(Lists::covers(&[1, 2][..], &[2, 4][..]), false);
        mitra::check_eq!(Lists::covers(none, none), true);
    }
}
