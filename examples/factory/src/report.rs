//! What a diff's report points out (see report.mitra).

use crate::vocabulary::{Mode, Remark, Tally, TestReport};

pub struct Remarks;

impl Remarks {
    // mitra: implements Remarks::held
    pub fn held(t: Tally) -> bool {
        t.contradicted == 0 && t.unsupported == 0
    }

    // mitra: implements Remarks::of
    pub fn of(m: Mode, old_after: Tally, new_before: Tally, before: &TestReport, after: &TestReport) -> Vec<Remark> {
        if m != Mode::Diff {
            return vec![];
        }
        let mut rs = vec![if Remarks::held(old_after) { Remark::OldModelHolds } else { Remark::OldModelBroken }];
        if Remarks::held(new_before) {
            rs.push(Remark::NewModelHeldBefore);
        }
        if after.run <= before.run {
            rs.push(Remark::TestsNotGrown);
        }
        rs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vocabulary::Diagnostics;

    fn t(c: i64) -> Tally {
        Tally { explained: 2, assumed: 0, contradicted: c, unsupported: 0 }
    }
    fn run(n: i64) -> TestReport {
        TestReport { run: n, failed: 0, passed: vec![], said: Diagnostics::default() }
    }

    // mitra: supports Remarks::pointed_out
    #[test]
    fn a_diff_says_what_held_and_whether_tests_grew() {
        mitra::check_eq!(Remarks::of(Mode::Diff, t(0), t(0), &run(1), &run(1)), vec![Remark::OldModelHolds, Remark::NewModelHeldBefore, Remark::TestsNotGrown]);
        mitra::check_eq!(Remarks::of(Mode::Diff, t(1), t(1), &run(1), &run(2)), vec![Remark::OldModelBroken]);
        mitra::check_eq!(Remarks::of(Mode::Scratch, t(0), t(0), &run(1), &run(1)), vec![]);
    }
}
