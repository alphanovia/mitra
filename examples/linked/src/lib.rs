//! The code tied to model.mitra: your own, written as you would.

// mitra: implements Autonomy
// (Its derives on lines of their own, as rustfmt writes a long list:
// Mitra reads `Copy` there too, and copies it, never clones it.)
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
)]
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

    // mitra: implements Gate::raised
    pub fn raised(&self, by: i64) -> Gate {
        Gate { max_assumed: self.max_assumed.saturating_sub(by.saturating_abs()), autonomy: self.autonomy }
    }

    // mitra: implements Gate::level
    pub fn level(&self) -> Option<&Autonomy> {
        (self.autonomy.n > 0).then_some(&self.autonomy)
    }

    /// Whether the door numbered `door` is open: a helper of yours, not
    /// the model's `open`.
    pub fn open(&self, door: i64) -> bool {
        door < self.max_assumed
    }

    // mitra: implements Gate::allows
    pub fn allows(&self, assumed: i64) -> bool {
        self.autonomy.n > 0 && assumed <= self.max_assumed
    }
}

// mitra: implements Exit
/// How your program ends: your own, where std has one of the name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Exit {
    Success,
    Failure(u8),
}
