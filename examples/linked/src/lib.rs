//! The code tied to model.mitra: your own, written as you would.

// mitra: implements Autonomy
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Autonomy {
    pub n: i64,
}

// mitra: implements Gate
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gate {
    pub max_assumed: i64,
    pub autonomy: Autonomy,
}

impl Gate {
    // mitra: implements Gate::earn
    /// One level more after 20 clean changes, up to 2; none after a revert.
    pub fn earn(level: Autonomy, clean: i64, reverted: bool) -> Autonomy {
        if reverted {
            return Autonomy { n: 0 };
        }
        match clean >= 20 && level.n < 2 {
            true => Autonomy { n: level.n + 1 },
            false => level,
        }
    }

    // mitra: implements Gate::allows
    pub fn allows(&self, assumed: i64) -> bool {
        self.autonomy.n > 0 && assumed <= self.max_assumed
    }
}
